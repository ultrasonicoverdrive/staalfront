//! WP11.11a: the war grade on the GPU. The LUT and the post pass against the CPU function
//! (`sf_render::grade`), the neutral look as a copy, the UI and the icons left alone by the grade,
//! the HDR target recreated on a resize, and one golden of the `bleach` look.
//!
//! Same adapter rules as `screenshot.rs`: a software adapter is preferred (DX12 WARP on Windows,
//! lavapipe elsewhere); no adapter is a failure, on CI a missing software adapter is not masked.
//! Regenerate the golden with `SF_UPDATE_GOLDEN=1 cargo test -p sf_render --test grade_gpu`.

use std::path::PathBuf;

use sf_data::grade_look::{GradeLook, GradeParams};
use sf_data::light_look::LightLook;
use sf_data::map::Map;
use sf_render::camera::DVec2;
use sf_render::grade::{display, grade_image, linear_to_srgb8, srgb8_to_linear};
use sf_render::icons::{IconConfig, IconId, IconInstance};
use sf_render::image::{self, Rgba8, Tolerance, compare};
use sf_render::scene::{Lighting, world_markers};
use sf_render::{Camera, CameraConfig, GpuOptions, OverlayFrame, Renderer};

const W: u32 = 320;
const H: u32 = 180;

/// As `screenshot.rs`: 12/255 per channel, at most 2 % of the pixels.
const TOLERANCE: Tolerance = Tolerance {
    channel: 12,
    max_ratio: 0.02,
};

fn renderer(w: u32, h: u32) -> Renderer {
    Renderer::headless(w, h, &GpuOptions::software())
        .or_else(|software_err| {
            if std::env::var_os("CI").is_some() {
                return Err(software_err);
            }
            Renderer::headless(w, h, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"))
}

fn looks() -> GradeLook {
    GradeLook::embedded()
}

/// The pictures of the pixel tests carry no scene: an empty scene, no terrain.
fn picture_renderer(w: u32, h: u32, look: GradeParams, seed: u32) -> Renderer {
    let mut r = renderer(w, h);
    r.set_scene(&[]);
    r.set_grade(look);
    r.set_grade_seed(seed);
    r
}

/// Largest per-channel difference of two same-size pictures.
fn max_diff(a: &Rgba8, b: &Rgba8) -> u8 {
    assert_eq!((a.width, a.height), (b.width, b.height));
    a.pixels
        .chunks_exact(4)
        .zip(b.pixels.chunks_exact(4))
        .flat_map(|(p, q)| (0..3).map(|i| p[i].abs_diff(q[i])))
        .max()
        .unwrap_or(0)
}

/// 17 values per channel: not the LUT's own nodes (those are at multiples of 255 / 32 = 7.97), so
/// every colour is interpolated between eight nodes.
fn grid_values() -> Vec<u8> {
    (0..17).map(|i| (i * 15 + 7) as u8).collect()
}

/// Every colour of the 17 x 17 x 17 grid, in a picture of 100 x 50 pixels (the rest repeats the
/// last colour).
fn grid_picture() -> Rgba8 {
    let values = grid_values();
    let mut px = Vec::with_capacity(100 * 50 * 4);
    'fill: for &r in &values {
        for &g in &values {
            for &b in &values {
                px.extend_from_slice(&[r, g, b, 255]);
            }
        }
        if px.len() >= 100 * 50 * 4 {
            break 'fill;
        }
    }
    let last = [values[16], values[16], values[16], 255];
    while px.len() < 100 * 50 * 4 {
        px.extend_from_slice(&last);
    }
    px.truncate(100 * 50 * 4);
    Rgba8::new(100, 50, px)
}

/// A picture with every kind of colour in it, for the vignette and grain test.
fn gradient_picture(w: u32, h: u32) -> Rgba8 {
    let mut px = Vec::new();
    for y in 0..h {
        for x in 0..w {
            px.extend_from_slice(&[
                (x * 255 / (w - 1)) as u8,
                (y * 255 / (h - 1)) as u8,
                ((x + y) * 255 / (w + h - 2)) as u8,
                255,
            ]);
        }
    }
    Rgba8::new(w, h, px)
}

/// The LUT against the grade function. Walks the whole 17^3 grid for every shipped preset with the
/// vignette and grain off, and holds the GPU to 2/255 of `display()` (`grade()` behind the look's tone curve).
#[test]
fn the_gpu_lut_matches_the_cpu_grade_within_two_levels_for_every_shipped_preset() {
    let input = grid_picture();
    for preset in &looks().presets {
        let look = GradeParams {
            vignette: 0.0,
            grain: 0.0,
            ..preset.look
        };
        let mut r = picture_renderer(100, 50, look, 0);
        let out = r.grade_image(&input).expect("grade the picture");
        let mut worst = 0u8;
        let mut at = [0u8; 3];
        for (i, (p, q)) in input
            .pixels
            .chunks_exact(4)
            .zip(out.pixels.chunks_exact(4))
            .enumerate()
        {
            // The last colours of the picture are padding; they are still graded.
            let _ = i;
            let want = display(&look, [p[0], p[1], p[2]].map(srgb8_to_linear)).map(linear_to_srgb8);
            for k in 0..3 {
                let d = want[k].abs_diff(q[k]);
                if d > worst {
                    worst = d;
                    at = [p[0], p[1], p[2]];
                }
            }
        }
        println!(
            "preset {}: largest LUT error {worst}/255 at input {at:?}",
            preset.name
        );
        assert!(
            worst <= 2,
            "preset {}: the GPU differs from display() by {worst}/255 at input {at:?}",
            preset.name
        );
    }
}

/// WP11.18a: light far over 1. Every shipped look on a grid of linear light up to 8 with the vignette and the grain
/// off: the GPU is within 2/255 of `grade::display` (the tone curve where the look has one, a cut at 1 where not),
/// also at a pre-exposure of a stop, which has to come before the curve.
#[test]
fn the_gpu_shows_light_up_to_8_as_the_cpu_display_does_for_every_shipped_preset() {
    let levels = [
        0.0_f32, 0.05, 0.18, 0.4, 0.7, 0.76, 0.8, 1.0, 1.4, 2.0, 3.0, 4.5, 6.0, 8.0,
    ];
    let mut light = Vec::new();
    for r in levels {
        for g in levels {
            for b in levels {
                light.push([r, g, b]);
            }
        }
    }
    light.resize(70 * 40, [8.0; 3]);
    let mut looks: Vec<(String, GradeParams)> = looks()
        .presets
        .iter()
        .map(|p| (p.name.clone(), p.look))
        .collect();
    let mut up = looks[4].1;
    up.tone
        .as_mut()
        .expect("clear_day has a tone curve")
        .pre_exposure = 1.0;
    looks.push(("clear_day, a stop up".to_owned(), up));
    for (name, look) in looks {
        let look = GradeParams {
            vignette: 0.0,
            grain: 0.0,
            ..look
        };
        let mut r = picture_renderer(70, 40, look, 0);
        let out = r.grade_light(&light).expect("grade the light");
        let mut worst = (0u8, [0.0; 3]);
        for (c, q) in light.iter().zip(out.pixels.chunks_exact(4)) {
            let want = display(&look, *c).map(linear_to_srgb8);
            for k in 0..3 {
                let d = want[k].abs_diff(q[k]);
                if d > worst.0 {
                    worst = (d, *c);
                }
            }
        }
        println!("{name}: largest error {}/255 at {:?}", worst.0, worst.1);
        assert!(worst.0 <= 2, "{name}: {}/255 at {:?}", worst.0, worst.1);
    }
}

/// The vignette and the grain of the shader are the formulas of `grade::vignette` and
/// `grade::grain`: a whole graded picture agrees with `grade_image` of the CPU.
#[test]
fn the_gpu_vignette_and_grain_match_the_cpu_grade_image() {
    let input = gradient_picture(64, 48);
    let seed = 5;
    for preset in &looks().presets {
        let mut r = picture_renderer(64, 48, preset.look, seed);
        let gpu = r.grade_image(&input).expect("grade the picture");
        let cpu = grade_image(&preset.look, &input, seed);
        let d = max_diff(&gpu, &cpu);
        println!(
            "preset {}: GPU against CPU grade_image, largest difference {d}/255",
            preset.name
        );
        assert!(d <= 2, "preset {}: {d}/255", preset.name);
    }
}

/// The grain is a function of the seed: the same seed gives the same bytes, another seed moves it.
#[test]
fn the_grain_follows_the_seed_and_nothing_else() {
    let input = gradient_picture(64, 48);
    let bleach = *looks().preset("bleach").unwrap();
    let mut r = picture_renderer(64, 48, bleach, 7);
    let a = r.grade_image(&input).unwrap();
    let b = r.grade_image(&input).unwrap();
    assert_eq!(a, b, "the same seed, the same grain");
    r.set_grade_seed(8);
    let c = r.grade_image(&input).unwrap();
    assert_ne!(a, c, "another seed, other grain");
    let d = max_diff(&a, &c);
    // 2.5 % of 255 is 6.4 levels either way: two seeds differ by up to twice that and not by far more.
    assert!((1..=14).contains(&d), "grain moved by {d}/255");
    // Grain off: the seed does nothing.
    let quiet = GradeParams {
        grain: 0.0,
        ..bleach
    };
    r.set_grade(quiet);
    let e = r.grade_image(&input).unwrap();
    r.set_grade_seed(9);
    assert_eq!(e, r.grade_image(&input).unwrap());
}

/// The neutral look copies the scene: sRGB bytes into linear half floats and back are the same
/// bytes.
#[test]
fn the_neutral_look_is_a_copy() {
    let input = gradient_picture(64, 48);
    let mut r = picture_renderer(64, 48, GradeParams::NEUTRAL, 3);
    let out = r.grade_image(&input).unwrap();
    assert!(max_diff(&out, &input) <= 1, "{}", max_diff(&out, &input));
    println!(
        "neutral round trip through the HDR target: largest difference {}/255",
        max_diff(&out, &input)
    );
}

/// A look is baked once: setting the same look again, or the neutral one, does not bake again, and
/// going back to a look that was in the LUT gives the same picture.
#[test]
fn the_lut_follows_the_look_that_was_set() {
    let input = gradient_picture(64, 48);
    let l = looks();
    let mut r = picture_renderer(64, 48, *l.preset("bleach").unwrap(), 0);
    let bleach = r.grade_image(&input).unwrap();
    r.set_grade(*l.preset("dusk").unwrap());
    let dusk = r.grade_image(&input).unwrap();
    assert!(max_diff(&bleach, &dusk) > 10, "two looks, two pictures");
    r.set_grade(GradeParams::NEUTRAL);
    assert!(max_diff(&r.grade_image(&input).unwrap(), &input) <= 1);
    r.set_grade(*l.preset("bleach").unwrap());
    assert_eq!(r.grade_image(&input).unwrap(), bleach);
}

/// The world is graded, the UI and the strategic icons are not: the pixel of an egui rectangle and
/// of an icon are the same with the grade on and off, and the world under them is not.
#[test]
fn the_ui_and_the_icons_keep_their_colours_under_the_grade() {
    let map =
        Map::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/test64"))
            .expect("test map");
    let camera = Camera::new(
        CameraConfig {
            map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
            far_margin: 0.25,
            ..CameraConfig::default()
        },
        W,
        H,
    );
    let mut cam = camera;
    cam.set_zoom(0.3);
    cam.set_focus(DVec2::new(32.0, 32.0));

    let icon_rgb = [0.8_f32, 0.1, 0.1];
    let ground = map.height_at(32.0, 32.0);
    let icon = IconInstance::new(
        [32.0, ground + 2.0, 32.0],
        IconId(0),
        icon_rgb,
        sf_render::icons::Blend::ICONS,
    );
    // One renderer at a time: a second headless one in the same thread waits for the first forever.
    let frame = |look: GradeParams| -> (Rgba8, u32) {
        let mut r = renderer(W, H);
        r.set_scene(&[]);
        r.set_terrain(&map);
        r.set_view_proj(cam.view_proj());
        r.set_icons(&[icon], IconConfig::default().params(1.0));
        r.set_grade(look);
        r.set_overlay(rect_frame());
        let img = r.render_to_image().expect("render");
        (img, r.draw_stats().icon_instances)
    };
    let (neutral, _) = frame(GradeParams::NEUTRAL);
    let (graded, icons_drawn) = frame(*looks().preset("bleach").unwrap());
    assert_eq!(icons_drawn, 1, "the icon was drawn");

    // The egui rectangle at (20..60, 20..50): the same bytes.
    for y in 24..46 {
        for x in 24..56 {
            assert_eq!(
                neutral.pixel(x, y),
                graded.pixel(x, y),
                "UI pixel ({x},{y}) changed under the grade"
            );
        }
    }
    let ui = graded.pixel(40, 35);
    assert!(
        ui[0] >= 190 && ui[1] <= 60 && ui[2] <= 60,
        "the rectangle is its own red, not graded: {ui:?}"
    );

    // The icon: every pixel of the neutral picture that is the icon's own colour (outside the UI
    // rectangle) is the same pixel with the grade on, and there are enough of them to be the icon.
    let want = icon_rgb.map(linear_to_srgb8);
    let icon_pixels: Vec<(u32, u32)> = (0..H)
        .flat_map(|y| (0..W).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = neutral.pixel(x, y);
            x > 70 && (0..3).all(|i| p[i].abs_diff(want[i]) <= 2)
        })
        .collect();
    assert!(
        icon_pixels.len() > 40,
        "the icon fill is {} pixels of {want:?}",
        icon_pixels.len()
    );
    for &(x, y) in &icon_pixels {
        assert_eq!(
            neutral.pixel(x, y),
            graded.pixel(x, y),
            "icon pixel ({x},{y})"
        );
    }

    // The world is graded: most of the picture differs between the two.
    let differing = (0..H)
        .flat_map(|y| (0..W).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let (a, b) = (neutral.pixel(x, y), graded.pixel(x, y));
            (0..3).any(|i| a[i].abs_diff(b[i]) > 6)
        })
        .count();
    assert!(
        differing > (W * H) as usize / 2,
        "only {differing} pixels were graded"
    );
}

/// The icons are drawn after the grade pass, so over the effects of the scene pass: at strategic zoom a
/// wreck's icon lies over the death flash under it (WP11.11a; before it the flash, drawn last, lay over
/// the icon). Every pixel of the icon is the same with and without a bright flash at its place.
#[test]
fn the_icon_lies_over_the_death_flash() {
    let map =
        Map::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/test64"))
            .expect("test map");
    let mut cam = Camera::new(
        CameraConfig {
            map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
            far_margin: 0.25,
            ..CameraConfig::default()
        },
        W,
        H,
    );
    cam.set_zoom(0.3);
    cam.set_focus(DVec2::new(32.0, 32.0));
    let icon_rgb = [0.1_f32, 0.1, 0.8];
    let at = [32.0, map.height_at(32.0, 32.0) + 2.0, 32.0];
    let icon = IconInstance::new(at, IconId(0), icon_rgb, sf_render::icons::Blend::ICONS);
    let flash = sf_render::effects::EffectInstance {
        position: at,
        size_px: 60.0,
        color: [6.0, 4.0, 1.0, 0.0],
    };
    let frame = |icons: &[IconInstance], effects: &[sf_render::effects::EffectInstance]| -> Rgba8 {
        let mut r = renderer(W, H);
        r.set_scene(&[]);
        r.set_terrain(&map);
        r.set_view_proj(cam.view_proj());
        r.set_icons(icons, IconConfig::default().params(1.0));
        r.set_effects(effects);
        r.render_to_image().expect("render")
    };
    let (plain, flashed) = (frame(&[icon], &[]), frame(&[icon], &[flash]));
    // The flash without the icon, against the bare ground: it must light the icon's pixels, or the
    // equality below would hold whatever the order (join J2, sweep D3).
    let (bare, flash_only) = (frame(&[], &[]), frame(&[], &[flash]));
    let want = icon_rgb.map(linear_to_srgb8);
    let icon_pixels: Vec<(u32, u32)> = (0..H)
        .flat_map(|y| (0..W).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = plain.pixel(x, y);
            (0..3).all(|i| p[i].abs_diff(want[i]) <= 2)
        })
        .collect();
    assert!(icon_pixels.len() > 40, "{} icon pixels", icon_pixels.len());
    let lit = icon_pixels
        .iter()
        .filter(|&&(x, y)| flash_only.pixel(x, y)[0] > bare.pixel(x, y)[0].saturating_add(20))
        .count();
    assert!(
        lit * 2 >= icon_pixels.len(),
        "the flash lies under the icon: {lit} of {} icon pixels lit without the icon",
        icon_pixels.len()
    );
    for &(x, y) in &icon_pixels {
        assert_eq!(
            plain.pixel(x, y),
            flashed.pixel(x, y),
            "icon pixel ({x},{y})"
        );
    }
    // The flash is drawn: pixels round the icon are brighter.
    let brighter = (0..H)
        .flat_map(|y| (0..W).map(move |x| (x, y)))
        .filter(|&(x, y)| flashed.pixel(x, y)[0] > plain.pixel(x, y)[0].saturating_add(20))
        .count();
    assert!(brighter > 20, "the flash shows round the icon: {brighter}");
}

/// An opaque egui rectangle of 40 x 30 points at (20, 20).
fn rect_frame() -> OverlayFrame {
    let ctx = egui::Context::default();
    let input = |time: f64| egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(W as f32, H as f32),
        )),
        time: Some(time),
        ..Default::default()
    };
    let ui = |ui: &mut egui::Ui| {
        egui::Area::new(egui::Id::new("rect"))
            .fixed_pos(egui::pos2(20.0, 20.0))
            .show(ui.ctx(), |ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(40.0, 30.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(rect, 0.0, egui::Color32::from_rgb(200, 30, 30));
            });
    };
    let warm_up = ctx.run_ui(input(0.0), ui);
    let out = ctx.run_ui(input(1.0), ui);
    let mut textures_delta = warm_up.textures_delta;
    textures_delta.append(out.textures_delta);
    OverlayFrame {
        jobs: ctx.tessellate(out.shapes, out.pixels_per_point),
        textures_delta,
        pixels_per_point: out.pixels_per_point,
    }
}

/// A resize makes the HDR target again at the new size, a resize to the same size does not, and
/// the frame that follows has the new size and a picture in it.
#[test]
fn a_resize_makes_the_hdr_target_again() {
    let mut r = renderer(64, 48);
    r.set_grade(*looks().preset("bleach").unwrap());
    assert_eq!(r.hdr_target(), ((64, 48), 1));
    r.resize(64, 48);
    assert_eq!(
        r.hdr_target(),
        ((64, 48), 1),
        "the same size changes nothing"
    );
    r.resize(96, 72);
    assert_eq!(r.hdr_target(), ((96, 72), 2));
    let img = r.render_to_image().expect("render after the resize");
    assert_eq!((img.width, img.height), (96, 72));
    let first = img.pixel(0, 0);
    let distinct = (0..72)
        .flat_map(|y| (0..96).map(move |x| (x, y)))
        .filter(|&(x, y)| img.pixel(x, y) != first)
        .count();
    assert!(
        distinct > 500,
        "the resized frame has a scene in it: {distinct}"
    );
    r.resize(0, 10);
    assert_eq!(r.hdr_target(), ((96, 72), 2), "a zero size is ignored");
}

fn check_golden(name: &str, actual: &Rgba8) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os("SF_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        image::write_png(&path, actual).expect("write golden");
        return;
    }
    let expected = image::read_png(&path).unwrap_or_else(|e| {
        panic!(
            "cannot read {} ({e}); use SF_UPDATE_GOLDEN=1",
            path.display()
        )
    });
    let diff = compare(actual, &expected, TOLERANCE.channel).expect("same size");
    println!(
        "{name}: ratio {:.4}, max channel {}",
        diff.ratio(),
        diff.max_channel
    );
    if !diff.within(TOLERANCE) {
        let out = std::env::temp_dir().join(format!("actual_{name}"));
        image::write_png(&out, actual).ok();
        panic!(
            "{name} differs from golden: ratio {:.4} (actual in {})",
            diff.ratio(),
            out.display()
        );
    }
}

/// The terrain of the test map with the placeholder models on it, in the `bleach` look at a fixed
/// grain seed: the picture of the whole grade, golden-checked.
#[test]
fn the_bleach_look_on_terrain_and_models_matches_its_golden() {
    let map =
        Map::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/test64"))
            .expect("test map");
    let mut r = renderer(W, H);
    r.set_scene(&world_markers(map.width(), |x, z| map.height_at(x, z)));
    r.set_terrain(&map);
    r.set_grade(*looks().preset("bleach").unwrap());
    r.set_grade_seed(3);
    let mut cam = Camera::new(
        CameraConfig {
            map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
            far_margin: 0.25,
            ..CameraConfig::default()
        },
        W,
        H,
    );
    cam.set_zoom(0.05);
    cam.set_focus(DVec2::new(32.0, 32.0));
    r.set_view_proj(cam.view_proj());
    let img = r.render_to_image().expect("render");

    // The same scene without a grade is the colour the grade starts from: the bleach picture is
    // less saturated, so the golden cannot be the neutral one by accident.
    r.set_grade(GradeParams::NEUTRAL);
    let plain = r.render_to_image().expect("render");
    let sat = |im: &Rgba8| -> f64 {
        im.pixels
            .chunks_exact(4)
            .map(|p| {
                let (mx, mn) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
                f64::from(mx - mn)
            })
            .sum::<f64>()
            / f64::from(W * H)
    };
    println!(
        "mean channel spread: plain {:.1}, bleach {:.1}",
        sat(&plain),
        sat(&img)
    );
    // WP11.11b: the shipped bleach look desaturates less than in WP11.11a (global saturation 0.9, the
    // readability limits come first): 62.0 against 66.3 here, 0.935; was under 0.9.
    assert!(
        sat(&img) < sat(&plain) * 0.97,
        "the bleach look desaturates"
    );
    check_golden("grade_bleach_320.png", &img);
}

/// WP11.18a: the same scene in the `clear_day` light and look with a flash of light 6 in it: golden-checked. The
/// flash keeps its orange, where the cut at 1 of the looks before turns its body yellow.
#[test]
fn the_clear_day_look_with_a_flash_matches_its_golden() {
    let map =
        Map::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/test64"))
            .expect("test map");
    let light = LightLook::embedded().preset("clear_day").unwrap().light;
    let mut r = renderer(W, H);
    r.set_scene(&world_markers(map.width(), |x, z| map.height_at(x, z)));
    r.set_terrain(&map);
    r.set_lighting(Lighting::from_params(&light));
    let look = *looks().preset("clear_day").unwrap();
    r.set_grade(look);
    r.set_grade_seed(3);
    let mut cam = Camera::new(
        CameraConfig {
            map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
            far_margin: 0.25,
            ..CameraConfig::default()
        },
        W,
        H,
    );
    cam.set_zoom(0.05);
    cam.set_focus(DVec2::new(32.0, 32.0));
    r.set_view_proj(cam.view_proj());
    let at = [36.0, map.height_at(36.0, 34.0) + 2.0, 34.0];
    r.set_effects(&[sf_render::effects::EffectInstance {
        position: at,
        size_px: 60.0,
        color: [6.0, 2.4, 0.5, 0.0],
    }]);
    let golden = r.render_to_image().expect("render");
    r.set_grade(GradeParams { tone: None, ..look });
    let cut = r.render_to_image().expect("render");
    // The flash is orange (green 0.4 of red). Cut at 1 per channel its body turns yellow, green as bright as red; the
    // curve keeps it orange.
    let yellow = |im: &Rgba8| {
        let px = im.pixels.chunks_exact(4);
        px.filter(|p| p[0] > 180 && u32::from(p[1]) * 100 > u32::from(p[0]) * 93)
            .count()
    };
    println!(
        "yellow pixels: {} with the curve, {} cut",
        yellow(&golden),
        yellow(&cut)
    );
    assert!(yellow(&cut) > 500 && yellow(&golden) * 10 < yellow(&cut));
    check_golden("tone_clear_day_320.png", &golden);
}
