//! GPU equivalence test for look hot-reload (WP1.17):
//! reloading a look through `look_reload::apply_to_renderer` produces the exact
//! same pixels as starting fresh with that look.

use sf_data::ao_look::AoLook;
use sf_data::bloom_look::BloomLook;
use sf_data::haze_look::HazeLook;
use sf_game::light_state::LightState;
use sf_game::look_reload::{Change, apply_to_renderer};
use sf_game::{Options, Preset};
use sf_render::{GpuOptions, Renderer};

fn make_renderer(haze: &HazeLook, bloom: &BloomLook, ao: &AoLook, light: &LightState) -> Renderer {
    let mut r = Renderer::headless(128, 128, &GpuOptions::software()).unwrap();
    r.set_msaa(4);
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
    haze_y.enabled = true;

    let bloom_x = BloomLook::embedded();
    let mut bloom_y = bloom_x;
    bloom_y.enabled = true;

    let ao_x = AoLook::embedded();
    let mut ao_y = ao_x;
    ao_y.enabled = true;

    // Haze reload equivalence
    {
        let mut a = make_renderer(&haze_x, &bloom_x, &ao_x, &light);
        apply_to_renderer(&Change::Haze(haze_y), &mut a, &light, &options).unwrap();
        let img_a = a.render_to_image().unwrap();
        drop(a);
        let mut b = make_renderer(&haze_y, &bloom_x, &ao_x, &light);
        let img_b = b.render_to_image().unwrap();
        assert_eq!(img_a, img_b, "haze mismatch");
    }

    // Bloom reload equivalence
    {
        let mut a = make_renderer(&haze_x, &bloom_x, &ao_x, &light);
        apply_to_renderer(&Change::Bloom(bloom_y), &mut a, &light, &options).unwrap();
        let img_a = a.render_to_image().unwrap();
        drop(a);
        let mut b = make_renderer(&haze_x, &bloom_y, &ao_x, &light);
        let img_b = b.render_to_image().unwrap();
        assert_eq!(img_a, img_b, "bloom mismatch");
    }

    // AO reload equivalence
    {
        let mut a = make_renderer(&haze_x, &bloom_x, &ao_x, &light);
        apply_to_renderer(&Change::Ao(ao_y), &mut a, &light, &options).unwrap();
        let img_a = a.render_to_image().unwrap();
        drop(a);
        let mut b = make_renderer(&haze_x, &bloom_x, &ao_y, &light);
        let img_b = b.render_to_image().unwrap();
        assert_eq!(img_a, img_b, "ao mismatch");
    }
}
