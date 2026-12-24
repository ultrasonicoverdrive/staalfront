//! The distance haze (WP11.11k), CPU side: the layout the shaders read, the function and its CPU copy, the focus
//! distance, the uniform and the copies in the two shaders. The pixels are in `tests/haze_gpu.rs`.

use super::*;
use crate::scene::PlaceholderCamera;

/// The fixed look of the tests of the mechanism, not the shipped one (WP11.18b).
fn look() -> HazeLook {
    HazeLook::test_look()
}

fn colours() -> HazeColours {
    HazeColours {
        colour: [0.12, 0.14, 0.18],
        sun_tint: [0.16, 0.14, 0.12],
    }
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

/// The text of a WGSL function, with the comments and the line ends taken out.
fn fn_text(wgsl: &str, name: &str) -> String {
    let at = wgsl
        .find(&format!("fn {name}("))
        .unwrap_or_else(|| panic!("fn {name}"));
    let end = wgsl[at..].find("\n}").unwrap();
    wgsl[at..at + end + 2]
        .replace("\r\n", "\n")
        .lines()
        .map(|l| l.split("//").next().unwrap().trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_params_are_a_matrix_and_nine_vec4_and_the_two_shaders_have_the_same_struct() {
    assert_eq!(std::mem::size_of::<HazeParams>(), 64 + 9 * 16);
    let a = struct_text(crate::composite::COMPOSITE_SHADER, "HazeParams");
    let b = struct_text(crate::smoke::SMOKE_SHADER, "HazeParams");
    assert_eq!(a, b, "composite.wgsl and smoke.wgsl disagree on HazeParams");
    let names: Vec<&str> = a
        .lines()
        .skip(1)
        .filter(|l| l.contains(':'))
        .map(|l| l.split(':').next().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "inv_view_proj",
            "eye",
            "near",
            "far",
            "height",
            "colour",
            "sun_tint",
            "sun",
            "fog",
            "size"
        ]
    );
}

#[test]
fn the_haze_functions_are_the_same_text_in_the_composite_and_in_the_smoke() {
    for name in ["haze_amount", "fog_explored", "haze_colour"] {
        assert_eq!(
            fn_text(crate::composite::COMPOSITE_SHADER, name),
            fn_text(crate::smoke::SMOKE_SHADER, name),
            "{name}"
        );
    }
}

#[test]
fn nothing_is_hazed_up_to_the_start_and_it_grows_towards_the_caps() {
    let l = look();
    // Up to the first start (1 focus distance, the screen's centre): nothing, at any height.
    for u in [0.0, 0.5, 0.9, 1.0] {
        assert_eq!(amount(&l, u * 40.0, 40.0, 0.0), 0.0, "u {u}");
        assert_eq!(amount(&l, u * 40.0, 40.0, 30.0), 0.0, "u {u}");
    }
    // Monotone in the distance, and under the two caps combined.
    let mut last = 0.0;
    for i in 0..400 {
        let a = amount(&l, 40.0 * (1.0 + i as f32 * 0.05), 40.0, 0.0);
        assert!(a >= last, "{i}");
        last = a;
    }
    let cap = 1.0 - (1.0 - l.near.max) * (1.0 - l.far.max);
    assert!(
        last <= cap + 1e-6 && last > cap - 0.01,
        "{last} against {cap}"
    );
}

#[test]
fn the_shipped_numbers_give_these_values_at_the_distances_of_a_game_view() {
    // Pinned as literals: 0 at the top corner of the nearest zoom at 16:9 (2.235), 21:9 (2.495) and 32:9 (3.12), the
    // farthest level ground a screen of the game shows; then what a low camera sees. Until WP11.18b (near.max 0.35 -> 0,
    // far.start 2.15 -> 3.2) it was 0.2561, 0.3016 and 0.5995 at u = 2.235, 2.495 and 8.
    let l = HazeLook::embedded();
    let at = |u: f32| amount(&l, u * 50.0, 50.0, 0.0);
    for u in [1.0, 2.235, 2.495, 3.12] {
        assert_eq!(at(u), 0.0, "u {u}");
    }
    assert!((at(4.0) - 0.0906).abs() < 5e-4, "{}", at(4.0));
    assert!((at(5.0) - 0.1812).abs() < 5e-4, "{}", at(5.0));
    assert!((at(8.0) - 0.3494).abs() < 5e-4, "{}", at(8.0));
}

/// WP11.18b, the frame skip: the farthest ground is that of the screen's top corners on the lowest ground, and
/// infinitely far when a corner looks over the horizon.
#[test]
fn the_farthest_ground_is_a_top_corners_on_the_lowest_ground() {
    // Pitch 45, field of view 45, square: the corner ray goes down 0.7071 * (1 - 0.4142) per 1.1589 metres.
    let vp = camera(14.0, 45.0);
    let at = |lowest: f32| farthest_ground(vp, lowest);
    assert!((at(0.0) - 27.70).abs() < 0.02, "{}", at(0.0));
    // The eye is 9.9 m up: ground 9.9 m lower is twice as far.
    assert!((at(-9.8995) - 55.40).abs() < 0.04, "{}", at(-9.8995));
    assert!((at(4.9497) - 13.85).abs() < 0.02, "{}", at(4.9497));
    // The top edge of a camera at pitch 20 is above the horizon (20 < 22.5); one under the ground hits nothing ahead.
    assert_eq!(farthest_ground(camera(14.0, 20.0), 0.0), f32::INFINITY);
    assert_eq!(at(20.0), f32::INFINITY);
}

#[test]
fn a_frame_is_skipped_only_when_the_haze_reaches_none_of_it() {
    let shipped = HazeLook::embedded();
    let game = camera(14.0, 45.0);
    // The corner at 1.98 focus distances; the shipped haze starts at 3.2.
    assert!(!shows(&shipped, game, 14.0, 0.0));
    assert!(shows(&look(), game, 14.0, 0.0), "the test look starts at 1");
    // On ground 8 m lower the corner is at 3.6.
    assert!(shows(&shipped, game, 14.0, -8.0));
    // A low camera, one that sees the horizon, and a focus nearer than the ground.
    assert!(shows(&shipped, camera(14.0, 25.0), 14.0, 0.0));
    assert!(shows(&shipped, camera(14.0, 20.0), 14.0, 0.0));
    assert!(shows(&shipped, game, 7.0, 0.0));
    // The pixels with nothing drawn take the haze at any distance.
    let sky = HazeLook {
        sky_amount: 0.5,
        ..shipped
    };
    assert!(shows(&sky, game, 14.0, 0.0));
}

#[test]
fn the_haze_scales_with_the_focus_distance_not_with_metres() {
    let l = look();
    for u in [1.2_f32, 1.8, 3.0] {
        let a = amount(&l, u * 20.0, 20.0, 0.0);
        let b = amount(&l, u * 200.0, 200.0, 0.0);
        assert!((a - b).abs() < 1e-6, "u {u}: {a} against {b}");
    }
}

#[test]
fn it_is_thicker_low_down_and_the_share_decides_how_much() {
    let l = look();
    let low = amount(&l, 100.0, 40.0, 0.0);
    let high = amount(&l, 100.0, 40.0, 60.0);
    // At the falloff height the share's part is down to 1 / e.
    let expected = low * ((1.0 - l.height.share) + l.height.share * (-1.0_f32).exp());
    assert!((high - expected).abs() < 1e-6, "{high} against {expected}");
    assert!(high < low);
    // Below the world's zero it counts as zero (a valley is not thicker than the ground).
    assert_eq!(amount(&l, 100.0, 40.0, -50.0), low);
    // Share 0 is the same at every height.
    let flat = HazeLook {
        height: sf_data::haze_look::Height {
            falloff_m: 60.0,
            share: 0.0,
        },
        ..l
    };
    assert_eq!(
        amount(&flat, 100.0, 40.0, 0.0),
        amount(&flat, 100.0, 40.0, 60.0)
    );
}

#[test]
fn each_layer_adds_its_part_and_they_combine_as_two_filters() {
    let l = look();
    let none = sf_data::haze_look::Layer {
        start: 1.0,
        reach: 2.0,
        max: 0.0,
    };
    // Three focus distances out: past both starts (1.0 and 2.15).
    let (d, f) = (150.0, 50.0);
    let both = amount(&l, d, f, 0.0);
    let near_only = amount(&HazeLook { far: none, ..l }, d, f, 0.0);
    let far_only = amount(&HazeLook { near: none, ..l }, d, f, 0.0);
    assert!(near_only > 0.0 && far_only > 0.0 && both > near_only && both > far_only);
    // 1 - (1 - a)(1 - b).
    assert!((both - (1.0 - (1.0 - near_only) * (1.0 - far_only))).abs() < 1e-6);
}

#[test]
fn the_colour_turns_to_the_sun_side_only_looking_towards_the_sun() {
    let l = look();
    let c = colours();
    let sun = sun_horizontal(Vec3::new(0.5, -0.8, 0.4));
    // Away from the sun, and across it: the haze colour.
    assert_eq!(colour(&l, &c, -sun, sun, 1.0), Vec3::from_array(c.colour));
    let across = Vec2::new(-sun.y, sun.x);
    assert_eq!(colour(&l, &c, across, sun, 1.0), Vec3::from_array(c.colour));
    // Towards it: amount * 1 of the way (sun_glow.amount 0.5, power irrelevant at cos 1).
    let toward = colour(&l, &c, sun, sun, 1.0);
    let expect = Vec3::from_array(c.colour).lerp(Vec3::from_array(c.sun_tint), l.sun_glow.amount);
    assert!((toward - expect).abs().max_element() < 1e-6);
    // No haze, no glow.
    assert_eq!(colour(&l, &c, sun, sun, 0.0), Vec3::from_array(c.colour));
}

#[test]
fn the_sun_direction_of_the_shipped_day_looks_towards_north_west() {
    // The light travels (0.5, -0.8, 0.4): the sun stands at (-0.5, ., -0.4): west and north (-z).
    let s = sun_horizontal(Vec3::new(0.5, -0.8, 0.4));
    assert!(
        (s.x - -0.7809).abs() < 1e-3 && (s.y - -0.6247).abs() < 1e-3,
        "{s}"
    );
    assert_eq!(sun_horizontal(Vec3::new(0.0, -1.0, 0.0)), Vec2::ZERO);
}

fn camera(dist: f32, pitch_deg: f32) -> Mat4 {
    let p = pitch_deg.to_radians();
    PlaceholderCamera {
        eye: Vec3::new(0.0, 0.0, 0.0) + Vec3::new(0.0, p.sin(), p.cos()) * dist,
        target: Vec3::ZERO,
        fov_y_radians: 45_f32.to_radians(),
    }
    .view_proj(1.0)
}

#[test]
fn the_focus_is_the_distance_to_where_the_view_axis_meets_the_ground() {
    for (dist, pitch) in [(14.0, 45.0), (60.0, 55.0), (300.0, 80.0)] {
        let f = focus_from_ground(camera(dist, pitch), 0.0).unwrap();
        assert!((f - dist).abs() < dist * 1e-3, "{f} against {dist}");
    }
    // A camera looking at the sky has none.
    let up = PlaceholderCamera {
        eye: Vec3::new(0.0, 5.0, 0.0),
        target: Vec3::new(0.0, 9.0, -10.0),
        fov_y_radians: 45_f32.to_radians(),
    }
    .view_proj(1.0);
    assert_eq!(focus_from_ground(up, 0.0), None);
}

#[test]
fn the_uniform_carries_the_look_the_colours_the_camera_and_the_focus() {
    let vp = camera(14.0, 45.0);
    let p = HazeParams::new(
        vp,
        &look(),
        &colours(),
        Vec3::new(0.5, -0.8, 0.4),
        Some(14.0),
        [1.0, 0.25, 0.5, 0.0],
        (256, 128),
    );
    assert_eq!(p.near, [1.0, 1.0, 0.35, 0.0]);
    assert_eq!(p.far, [2.15, 4.0, 0.5, 0.0]);
    assert_eq!(p.height, [60.0, 0.6, 0.5, 4.0]);
    assert_eq!(p.colour, [0.12, 0.14, 0.18, 0.0]);
    assert_eq!(p.sun_tint, [0.16, 0.14, 0.12, 1.0]);
    assert_eq!(p.fog, [1.0, 0.25, 0.5, 0.0]);
    assert_eq!(p.size, [256.0, 128.0, 0.0, 0.0]);
    assert_eq!(p.eye[3], 14.0);
    let eye = crate::surface::eye_from_view_proj(vp);
    assert!((Vec3::new(p.eye[0], p.eye[1], p.eye[2]) - eye).length() < 1e-4);
    // The inverse maps the clip centre back onto the view axis.
    let inv = Mat4::from_cols_array_2d(&p.inv_view_proj);
    let w = inv * Vec4::new(0.0, 0.0, 0.5, 1.0);
    let at = w.truncate() / w.w;
    assert!((at - eye).normalize().dot((Vec3::ZERO - eye).normalize()) > 0.9999);
    // No focus: out of reach, nothing is hazed.
    let none = HazeParams::new(
        vp,
        &look(),
        &colours(),
        Vec3::new(0.5, -0.8, 0.4),
        None,
        [0.0; 4],
        (256, 256),
    );
    assert_eq!(none.eye[3], NO_FOCUS);
    assert_eq!(amount(&look(), 1.0e5, NO_FOCUS, 0.0), 0.0);
}

#[test]
fn the_renderers_default_colours_are_those_of_the_neutral_preset() {
    let n = sf_data::light_look::LightLook::embedded()
        .preset("neutral")
        .unwrap()
        .haze;
    assert_eq!(crate::renderer::DEFAULT_HAZE_LIGHT, n);
}

#[test]
fn the_blend_is_the_composite_blend() {
    let out = blend(Vec3::new(0.2, 0.4, 0.6), Vec3::new(0.5, 0.5, 0.5), 0.25);
    assert!((out - Vec3::new(0.275, 0.425, 0.575)).abs().max_element() < 1e-6);
    assert_eq!(
        blend(Vec3::new(0.2, 0.4, 0.6), Vec3::ONE, 0.0),
        Vec3::new(0.2, 0.4, 0.6)
    );
}

#[test]
fn the_composite_shader_has_the_three_entry_points() {
    let text = crate::composite::COMPOSITE_SHADER;
    for entry in [
        "fn fs_main(",
        "fn fs_both(",
        "fn fs_haze_only(",
        "fn fs_debug(",
    ] {
        assert!(text.contains(entry), "{entry}");
    }
}
