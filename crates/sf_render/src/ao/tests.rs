//! The ambient occlusion (WP11.11i), CPU side: the layout the shaders read, the camera numbers it is given, the
//! fade and the zoom after which the passes are skipped, the sizes, and the copies in the two shaders. The pixels
//! are in `tests/ao_gpu.rs`.

use super::*;
use crate::camera::{Camera, CameraConfig, DVec2};
use crate::scene::PlaceholderCamera;

fn look() -> AoLook {
    AoLook::embedded()
}

fn camera(zoom: f64, w: u32, h: u32) -> Camera {
    let cfg = CameraConfig {
        map_size: DVec2::new(1024.0, 1024.0),
        far_margin: 0.25,
        ..CameraConfig::default()
    };
    let mut c = Camera::new(cfg, w, h);
    c.set_zoom(zoom);
    c.set_focus(DVec2::new(512.0, 512.0));
    c
}

/// The text of a WGSL `struct name { ... };` item, with the comments and the line ends taken out.
fn struct_text(wgsl: &str, name: &str) -> String {
    let at = wgsl
        .find(&format!("struct {name} {{"))
        .unwrap_or_else(|| panic!("struct {name}"));
    let end = wgsl[at..].find("};").unwrap();
    wgsl[at..at + end + 2]
        .replace("\r\n", "\n")
        .lines()
        .map(|l| l.split("//").next().unwrap().trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_params_are_five_vec4_and_the_two_shaders_have_the_same_struct() {
    assert_eq!(std::mem::size_of::<AoParams>(), 80);
    let rust_fields = ["cam", "depth", "size", "look", "fade"];
    let a = struct_text(AO_SHADER, "AoParams");
    let b = struct_text(crate::composite::COMPOSITE_SHADER, "AoParams");
    assert_eq!(a, b, "ao.wgsl and composite.wgsl disagree on AoParams");
    let names: Vec<&str> = a
        .lines()
        .skip(1)
        .filter(|l| l.contains(':'))
        .map(|l| l.split(':').next().unwrap())
        .collect();
    assert_eq!(names, rust_fields);
    assert!(a.lines().filter(|l| l.contains("vec4<f32>")).count() == 5);
}

#[test]
fn every_depth_token_is_replaced_for_both_sample_counts() {
    for text in [AO_SHADER, crate::composite::COMPOSITE_SHADER] {
        assert!(text.contains(DEPTH_TOKEN));
        let single = shader_source(text, false);
        let multi = shader_source(text, true);
        assert!(!single.contains(DEPTH_TOKEN) && !multi.contains(DEPTH_TOKEN));
        assert!(single.contains("var scene_depth: texture_depth_2d;"));
        assert!(multi.contains("var scene_depth: texture_depth_multisampled_2d;"));
    }
}

#[test]
fn the_tangents_are_the_cameras_field_of_view() {
    let fov = PlaceholderCamera::default().fov_y_radians;
    let (tx, ty) = tangents(PlaceholderCamera::default().view_proj(16.0 / 9.0));
    assert!((ty - (fov / 2.0).tan()).abs() < 1e-5, "{ty}");
    assert!((tx - ty * 16.0 / 9.0).abs() < 1e-4, "{tx}");
}

#[test]
fn a_depth_value_is_the_view_depth_the_projection_gave_it() {
    let vp = camera(0.3, 1600, 900).view_proj();
    let terms = crate::smoke::depth_terms(vp);
    for p in [
        glam::Vec3::new(512.0, 0.0, 512.0),
        glam::Vec3::new(520.0, 2.0, 500.0),
        glam::Vec3::new(490.0, 0.0, 530.0),
    ] {
        let c = vp * p.extend(1.0);
        let got = linear_depth(terms, c.z / c.w).unwrap();
        assert!(
            (got - c.w).abs() < 0.01 * c.w.max(1.0),
            "{p}: {got} against {}",
            c.w
        );
    }
    assert_eq!(linear_depth(terms, 1.0), None, "the far plane is nothing");
}

#[test]
fn the_fade_is_zero_at_to_one_at_from_and_never_falls_with_the_radius() {
    let (from, to) = (4.0, 1.5);
    assert_eq!(fade(to, from, to), 0.0);
    assert_eq!(fade(0.1, from, to), 0.0);
    assert_eq!(fade(from, from, to), 1.0);
    assert_eq!(fade(40.0, from, to), 1.0);
    assert!((fade(2.75, from, to) - 0.5).abs() < 1e-6);
    let mut last = 0.0;
    for i in 0..=100 {
        let f = fade(i as f32 * 0.06, from, to);
        assert!(f >= last);
        last = f;
    }
}

#[test]
fn the_radius_on_the_screen_follows_the_zoom_and_the_depth() {
    let vp = camera(0.3, 1600, 900).view_proj();
    let r = projected_radius_px(vp, 0.7, 50.0, 900.0);
    // Twice as far, half as wide; twice the radius, twice as wide.
    assert!((projected_radius_px(vp, 0.7, 100.0, 900.0) - r / 2.0).abs() < 1e-4);
    assert!((projected_radius_px(vp, 1.4, 50.0, 900.0) - r * 2.0).abs() < 1e-4);
    // Metres of the placeholder camera: 0.7 m at 10 m on a 900 px screen with a 45 degree field of view.
    let vp = PlaceholderCamera::default().view_proj(1.0);
    let expect = 0.7 * 450.0 / (22.5_f32.to_radians().tan()) / 10.0;
    assert!((projected_radius_px(vp, 0.7, 10.0, 900.0) - expect).abs() < 0.01);
}

#[test]
fn the_passes_are_skipped_from_the_zoom_where_the_ground_has_no_radius_left() {
    let look = look();
    let worth = |zoom: f64| worth_recording(camera(zoom, 1600, 900).view_proj(), 0.0, &look, 900.0);
    // Close: recorded. All the way out: not.
    assert!(worth(0.0));
    assert!(!worth(1.0));
    // Monotonic: once skipped it stays skipped on the way out.
    let mut skipped = false;
    let mut first = None;
    for i in 0..=100 {
        let z = f64::from(i) / 100.0;
        if !worth(z) {
            skipped = true;
            first.get_or_insert(z);
        } else {
            assert!(!skipped, "recorded again at zoom {z}");
        }
    }
    println!("the passes are skipped from zoom {first:?} at 1600 x 900");
    // The game's zooms for the pictures: 0.06 and 0.12 are recorded.
    assert!(worth(0.06) && worth(0.12));
    // A taller screen is a bigger radius: what was skipped on 900 px can be recorded on 2160 px.
    let z = first.expect("skipped somewhere");
    assert!(worth_recording(
        camera(z, 3840, 2160).view_proj(),
        0.0,
        &look,
        2160.0
    ));
}

#[test]
fn a_view_that_does_not_see_the_ground_records_the_passes() {
    // Looking straight up: the ray through the bottom of the screen never meets the ground.
    let vp = PlaceholderCamera {
        eye: glam::Vec3::new(0.0, 5.0, 0.0),
        target: glam::Vec3::new(0.0, 50.0, 0.1),
        fov_y_radians: 1.0,
    }
    .view_proj(1.0);
    assert_eq!(nearest_ground_depth(vp, 0.0), None);
    assert!(worth_recording(vp, 0.0, &look(), 900.0));
}

#[test]
fn the_nearest_ground_is_where_the_bottom_ray_meets_it() {
    let cam = PlaceholderCamera::default();
    let vp = cam.view_proj(1.0);
    let w = nearest_ground_depth(vp, 0.0).expect("hits");
    // Cross-check against the projection of a ground point on the bottom edge.
    let inv = vp.inverse();
    let p = inv * glam::Vec4::new(0.0, -1.0, 0.5, 1.0);
    let (near, far) = (
        inv * glam::Vec4::new(0.0, -1.0, 0.0, 1.0),
        inv * glam::Vec4::new(0.0, -1.0, 1.0, 1.0),
    );
    let (near, far) = (near.truncate() / near.w, far.truncate() / far.w);
    let t = -near.y / (far.y - near.y);
    let hit = near + (far - near) * t;
    assert!(hit.y.abs() < 1e-3 && p.w != 0.0);
    let clip = vp * hit.extend(1.0);
    assert!((clip.w - w).abs() < 1e-3);
    assert!((clip.y / clip.w + 1.0).abs() < 1e-3, "on the bottom edge");
}

#[test]
fn the_targets_are_small_and_counted() {
    // 1600 x 900 at half: 800 x 450 x (4 + 1 + 1) bytes; at full four times that.
    assert_eq!(ao_size((1600, 900), true), (800, 450));
    assert_eq!(ao_size((1601, 901), true), (801, 451));
    assert_eq!(ao_size((1600, 900), false), (1600, 900));
    assert_eq!(vram_bytes((1600, 900), true), 800 * 450 * 6);
    assert_eq!(vram_bytes((1600, 900), false), 1600 * 900 * 6);
    assert_eq!(step(true), 2);
    assert_eq!(step(false), 1);
    assert_eq!(PASSES, 5);
}

#[test]
fn the_uniform_carries_the_look_and_the_camera() {
    let vp = camera(0.3, 1600, 900).view_proj();
    let p = AoParams::new(vp, &look(), (1600, 900));
    let (tx, ty) = tangents(vp);
    assert_eq!(p.cam, [tx, ty, 2.0, 8.0]);
    assert_eq!(p.size, [1600.0, 900.0, 800.0, 450.0]);
    assert_eq!(p.look, [0.7, 1.0, 0.03, 48.0]);
    assert_eq!(p.fade, [4.0, 1.5, 12.0, 3.0]);
    let (a, b) = crate::smoke::depth_terms(vp);
    assert_eq!(p.depth, [a, b, 0.0, 0.0]);
    let mut full = look();
    full.half_res = false;
    let p = AoParams::new(vp, &full, (1600, 900));
    assert_eq!((p.cam[2], p.size[2], p.size[3]), (1.0, 1600.0, 900.0));
}

#[test]
fn the_composite_blend_is_dst_times_alpha_plus_rgb_and_keeps_the_alpha_channel() {
    use wgpu::{BlendFactor as F, BlendOperation as O};
    let b = crate::composite::BLEND;
    assert_eq!(
        (b.color.src_factor, b.color.dst_factor, b.color.operation),
        (F::One, F::SrcAlpha, O::Add)
    );
    assert_eq!(
        (b.alpha.src_factor, b.alpha.dst_factor, b.alpha.operation),
        (F::Zero, F::One, O::Add)
    );
}
