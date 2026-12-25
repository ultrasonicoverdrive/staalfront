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

/// The order of the game start before WP0.114c (the looks and the terrain first, the sample count last) and the
/// order now (the sample count first, the looks last) draw the same picture. One renderer does both, for one device:
/// after the old order everything is taken off again, which leaves what the new order has after its `set_msaa`, a
/// renderer at 4 samples with no terrain and no looks (`set_msaa` makes the depth, the targets and the scene
/// pipelines from the size and the count alone). The setters then build straight for 4 samples, where the old order
/// relies on the `rebuild_*` calls of `set_msaa`.
#[test]
fn the_sample_count_first_start_draws_the_picture_of_the_old_order() {
    use sf_render::camera::DVec2;
    let light = LightState::embedded(None).unwrap();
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
    // A glow at the height of the ground: the ground in front of it hides the lower half, so its bloom depends on
    // the scene's depth.
    let glow = EffectInstance {
        position: [32.0, map.height_at(32.0, 40.0), 40.0],
        size_px: 48.0,
        color: [1.0, 0.7, 0.3, 0.0],
    };
    let mut r = Renderer::headless(SIZE, SIZE, &GpuOptions::software()).unwrap();
    r.set_scene(&[]);
    r.set_effects_with_tracers(&[glow], 1);
    r.set_view_proj(cam.view_proj());
    r.set_focus_distance(Some(cam.distance() as f32));
    r.set_haze_light(light.haze_colours());
    r.set_bloom_light(light.bloom_light());
    let looks = |r: &mut Renderer| {
        r.set_ao(Some(AoLook::embedded())).unwrap();
        r.set_haze(Some(HazeLook::test_look())).unwrap();
        r.set_bloom(Some(BloomLook::embedded())).unwrap();
    };
    // Two pictures: with every look, then without the occlusion. While the occlusion is on its composite pass also
    // does the haze, so only the second one draws the haze's own pass.
    let draw = |r: &mut Renderer| {
        let picture = r.render_to_image().unwrap();
        assert!(r.ao_look().is_some() && r.haze_look().is_some() && r.bloom_look().is_some());
        let stats = r.draw_stats();
        assert!(stats.ao_passes > 0, "the occlusion is drawn");
        assert!(stats.bloom_passes > 0, "the bloom is drawn");
        r.set_ao(None).unwrap();
        let no_ao = r.render_to_image().unwrap();
        assert!(r.draw_stats().haze_passes > 0, "the haze is drawn");
        (picture, no_ao)
    };

    looks(&mut r);
    r.set_terrain(&map);
    assert_eq!(r.set_msaa(4), 4, "the software adapter takes 4 samples");
    let (old, old_no_ao) = draw(&mut r);

    r.set_bloom(None).unwrap();
    let no_bloom = r.render_to_image().unwrap();
    r.set_haze(None).unwrap();
    r.clear_terrain();
    r.set_terrain(&map);
    looks(&mut r);
    let (new, new_no_ao) = draw(&mut r);

    let first = old.pixel(0, 0);
    let flat = (0..SIZE).all(|y| (0..SIZE).all(|x| old.pixel(x, y) == first));
    assert!(!flat, "the picture shows the terrain, not one colour");
    assert_ne!(no_bloom, new_no_ao, "the bloom is in the picture");
    assert_eq!(old, new, "the start order moved a pixel");
    assert_eq!(
        old_no_ao, new_no_ao,
        "the start order moved a pixel without the occlusion"
    );
}

/// The order of the game start itself (`boot::open_renderer`, then `Runner::start_step`, whose steps are taken in the
/// order of `Step`: `every_step_is_taken_once_and_in_order`): the surface look first, the sample count before the terrain, the terrain
/// before the three looks, and the sample count set once. The pictures of the test above are equal either
/// way; this pins which order the game takes, because the order is what saves the pipelines built twice.
#[test]
fn the_game_start_sets_the_samples_first_and_the_looks_after_the_terrain() {
    let opened = include_str!("../../src/runner/boot.rs");
    assert!(
        opened.contains("renderer.set_surface_look(surface);"),
        "the start sets the surface look"
    );
    // Without this line `--woods` would do nothing (WP11.20w-1).
    let woods = "renderer.set_foliage_look(options.woods.look(*renderer.foliage_look()));";
    let at = |line: &str| opened.find(line).unwrap_or_else(|| panic!("no {line}"));
    assert!(at("renderer.set_surface_look(surface);") < at(woods));
    assert!(at(woods) < at("renderer.start_ground_pipelines("));
    assert!(!opened.contains("set_msaa("), "nor the sample count there");
    let src = include_str!("../../src/runner.rs");
    let from = src.find("fn start_step(").expect("the start has steps");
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
        at("renderer.take_ground(made)"),
        at("renderer.set_ao("),
        at("renderer.set_haze("),
        at("renderer.set_bloom("),
    ];
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
}
