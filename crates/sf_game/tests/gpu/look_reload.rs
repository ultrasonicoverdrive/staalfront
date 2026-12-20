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
