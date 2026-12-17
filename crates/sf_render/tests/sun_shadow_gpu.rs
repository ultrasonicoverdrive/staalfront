//! WP11.11c: the sun shadow map on the GPU, on the built-in test scene (a ground plane, two cubes and a
//! pyramid, `scene::test_scene`).
//!
//! * Off is the default and switching it on and off again gives the picture of before, bit for bit.
//! * On, the ground on the far side of a cube from the sun is darker, the ground on its sun side is not
//!   (no acne on the plane, which is a caster and a receiver at once).
//! * A golden of the scene with the `day` shadow on (`tests/golden/sun_shadow_256.png`).
//!
//! One headless renderer per test thread (the renderer takes turns on the GPU itself).
//! Regenerate the golden with `SF_UPDATE_GOLDEN=1 cargo test -p sf_render --test sun_shadow_gpu`.

use std::path::PathBuf;

use sf_data::light_look::LightLook;
use sf_render::glam::Vec3;
use sf_render::image::{self, Rgba8, Tolerance, compare};
use sf_render::scene::{Lighting, PlaceholderCamera};
use sf_render::sun_shadow::SunShadow;
use sf_render::{GpuOptions, Renderer};

const SIZE: u32 = 256;

const TOLERANCE: Tolerance = Tolerance {
    channel: 12,
    max_ratio: 0.02,
};

fn renderer() -> Renderer {
    Renderer::headless(SIZE, SIZE, &GpuOptions::software())
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(SIZE, SIZE, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"))
}

/// The `day` shadow of the shipped file.
fn day() -> SunShadow {
    let look = LightLook::embedded();
    SunShadow::from_params(&look.preset("day").unwrap().shadow, &look.shadow_map)
}

/// The pixel a world point lands on, with the renderer's default (placeholder) camera.
fn pixel(world: Vec3) -> (u32, u32) {
    let c = PlaceholderCamera::default().view_proj(1.0) * world.extend(1.0);
    let n = c.truncate() / c.w;
    let s = SIZE as f32;
    (
        ((n.x * 0.5 + 0.5) * s) as u32,
        ((0.5 - n.y * 0.5) * s) as u32,
    )
}

/// The mean of the three channels in a 3 x 3 block round `world`.
fn level(img: &Rgba8, world: Vec3) -> f32 {
    let (x, y) = pixel(world);
    let mut sum = 0.0;
    for dy in 0..3 {
        for dx in 0..3 {
            let p = img.pixel(x + dx - 1, y + dy - 1);
            sum += (f32::from(p[0]) + f32::from(p[1]) + f32::from(p[2])) / 3.0;
        }
    }
    sum / 9.0
}

#[test]
fn the_shadow_falls_away_from_the_sun_and_off_is_the_old_picture() {
    let mut r = renderer();
    // The default light: its sun travels (0.5, -0.8, 0.4), towards east and south.
    assert_eq!(r.lighting().direction, Lighting::default().direction);
    assert!(r.sun_shadow().is_none(), "off is the default");
    let before = r.render_to_image().unwrap();
    r.set_sun_shadow(Some(day()));
    let on = r.render_to_image().unwrap();
    let stats = r.draw_stats();
    assert!(stats.sun_shadow_draw_calls > 0 && stats.sun_shadow_instances >= 4);
    r.set_sun_shadow(None);
    let off = r.render_to_image().unwrap();
    assert_eq!(r.draw_stats().sun_shadow_draw_calls, 0);
    assert!(
        before.pixels == off.pixels,
        "switched off again is the picture of before, bit for bit"
    );

    // The red cube stands at (-2.4, 0) with a side of 1.6 m (turned 20 degrees, so at most 1.13 m from
    // its centre). Its top casts (1.0, 0.8) m further along the sun's way.
    let centre = Vec3::new(-2.4, 0.0, 0.0);
    let away = centre + Vec3::new(1.05, 0.0, 0.85);
    let sunward = centre - Vec3::new(1.05, 0.0, 0.85);
    let (a_off, a_on) = (level(&before, away), level(&on, away));
    let (s_off, s_on) = (level(&before, sunward), level(&on, sunward));
    println!("away from the sun: {a_off:.1} -> {a_on:.1}; sun side: {s_off:.1} -> {s_on:.1}");
    assert!(
        a_on < a_off - 15.0,
        "the far side lies in the cube's shadow"
    );
    assert!(
        (s_on - s_off).abs() <= 2.0,
        "the sun side is lit as before (no acne)"
    );
    // Open ground far from everything: unchanged too.
    let open = Vec3::new(-3.0, 0.0, -3.0);
    assert!(
        (level(&on, open) - level(&before, open)).abs() <= 2.0,
        "open ground"
    );
}

#[test]
fn the_scene_with_the_day_shadow_matches_the_golden() {
    let mut r = renderer();
    r.set_sun_shadow(Some(day()));
    let actual = r.render_to_image().unwrap();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/sun_shadow_256.png");
    if std::env::var_os("SF_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        image::write_png(&path, &actual).expect("write golden");
        return;
    }
    let golden = image::read_png(&path).expect("golden (SF_UPDATE_GOLDEN=1 makes it)");
    let diff = compare(&actual, &golden, TOLERANCE.channel).expect("same size");
    println!(
        "golden diff: {} of {} pixels, max channel {}",
        diff.differing, diff.total, diff.max_channel
    );
    assert!(diff.within(TOLERANCE));
}
