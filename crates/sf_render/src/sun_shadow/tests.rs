use super::*;
use sf_data::light_look::LightLook;

fn shipped() -> ShadowMapParams {
    LightLook::embedded().shadow_map
}

/// An RTS camera: from the south, above, looking down at `target`.
fn camera(target: Vec3, height: f32) -> Mat4 {
    let eye = target + Vec3::new(0.0, height, height * 0.6);
    let view = rh::view::look_at_mat4(eye, target, Vec3::Y);
    rh::proj::directx::perspective(45_f32.to_radians(), 16.0 / 9.0, 1.0, 2000.0) * view
}

const SUN: Vec3 = Vec3::new(0.5, -0.8, 0.4);

/// A pan by less than a texel moves the map by whole texels or not at all: a fixed world point keeps
/// the same fraction of a texel, so its shadow keeps its pixels. Without the snap of the centre the
/// fraction follows the pan (mutation: `snap = |v| v` fails this test).
#[test]
fn a_sub_texel_pan_keeps_a_static_shadow_on_the_same_texels() {
    let map = shipped();
    let base = fit(
        camera(Vec3::new(200.0, 0.0, 200.0), 60.0),
        SUN,
        (0.0, 4.0),
        &map,
    );
    let point = Vec3::new(203.0, 1.5, 198.0);
    let (bx, by, bz) = base.texel_of(point, map.size);
    for k in 1..12 {
        let shift = base.texel * 0.09 * k as f32;
        let moved = fit(
            camera(Vec3::new(200.0 + shift, 0.0, 200.0 - 0.7 * shift), 60.0),
            SUN,
            (0.0, 4.0),
            &map,
        );
        assert_eq!(
            moved.extent, base.extent,
            "the side does not change on a pan"
        );
        let (x, y, z) = moved.texel_of(point, map.size);
        let frac = |a: f32, b: f32| {
            let d = a - b;
            (d - d.round()).abs()
        };
        assert!(
            frac(x, bx) < 2e-3 && frac(y, by) < 2e-3,
            "pan {shift:.4} m: texel ({x:.4}, {y:.4}) against ({bx:.4}, {by:.4})"
        );
        // Depth is not snapped but only shifts with the box's near plane, the same for every point.
        assert!((z - bz).abs() < 0.05);
    }
}

/// The side is a whole number of `extent_step`s and the footprint fits inside.
#[test]
fn the_map_covers_the_footprint_in_whole_steps() {
    let map = shipped();
    for height in [20.0, 60.0, 150.0] {
        let cam = camera(Vec3::new(100.0, 0.0, 100.0), height);
        let f = fit(cam, SUN, (0.0, 4.0), &map);
        assert_eq!((f.extent / map.extent_step).fract(), 0.0);
        assert_eq!(f.texel, f.extent / map.size as f32);
        for p in footprint(cam, (0.0, 4.0)) {
            let (x, y, z) = f.texel_of(p, map.size);
            let s = map.size as f32;
            assert!(
                (0.0..=s).contains(&x) && (0.0..=s).contains(&y) && (0.0..=1.0).contains(&z),
                "height {height}: {p} at ({x}, {y}, {z})"
            );
        }
    }
}

/// A caster above the ground and the ground point its shadow falls on (further along the sun's
/// light) share a texel, and the caster is nearer the sun (smaller depth): the receiver there reads
/// "shadowed". The ground point on the sun's side of the caster does not share it.
#[test]
fn a_casters_shadow_falls_away_from_the_sun() {
    let map = shipped();
    let f = fit(
        camera(Vec3::new(64.0, 0.0, 64.0), 40.0),
        SUN,
        (0.0, 4.0),
        &map,
    );
    let top = Vec3::new(64.0, 3.0, 64.0);
    let dir = SUN.normalize();
    let on_ground = top + dir * (3.0 / -dir.y);
    assert!(
        on_ground.x > top.x && on_ground.z > top.z,
        "east and south: away from the sun"
    );
    let (tx, ty, tz) = f.texel_of(top, map.size);
    let (gx, gy, gz) = f.texel_of(on_ground, map.size);
    assert!((tx - gx).abs() < 0.01 && (ty - gy).abs() < 0.01);
    assert!(tz < gz, "the caster is nearer the sun");
    let sunward = top - dir * (3.0 / -dir.y);
    let (sx, sy, _) = f.texel_of(Vec3::new(sunward.x, 0.0, sunward.z), map.size);
    assert!((sx - tx).abs() + (sy - ty).abs() > 10.0);
}

/// Full shadow takes `strength` of the sun and leaves the ambient.
#[test]
fn full_shadow_keeps_the_ambient_and_takes_strength_of_the_sun() {
    let look = LightLook::embedded();
    let p = look.preset("day").unwrap();
    let s = SunShadow::from_params(&p.shadow, &look.shadow_map);
    let light = Lighting::from_params(&p.light);
    let dark = s.in_full_shadow(&light);
    assert_eq!(dark.ambient, light.ambient);
    assert_eq!(dark.ambient_ground, light.ambient_ground);
    assert!((dark.color - light.color * 0.4).abs().max_element() < 1e-6);
}

/// WP11.18a: how deep the shade on level ground is against the sun beside it, per light, and that a unit keeps more
/// of the sun than the ground it stands on. The old looks have one strength for both.
#[test]
fn the_shade_on_the_ground_is_as_deep_as_each_look_asks() {
    let look = LightLook::embedded();
    let luma = |v: Vec3| v.dot(Vec3::new(0.2126, 0.7152, 0.0722));
    for (name, ground, unit) in [
        ("day", 0.549, 0.549),
        ("clear_day", 0.443, 0.489),
        ("low_dusk", 0.549, 0.581),
        ("grey_day", 0.714, 0.771),
    ] {
        let p = look.preset(name).unwrap();
        let s = SunShadow::from_params(&p.shadow, &look.shadow_map);
        let light = Lighting::from_params(&p.light);
        let sun = luma(light.lit(Vec3::Y));
        let g = luma(s.ground_in_full_shadow(&light).lit(Vec3::Y)) / sun;
        let u = luma(s.in_full_shadow(&light).lit(Vec3::Y)) / sun;
        println!("{name}: shade to sun on level ground {g:.3}, on a unit's top {u:.3}");
        assert!((g - ground).abs() < 0.005, "{name}: ground {g:.3}");
        assert!((u - unit).abs() < 0.005, "{name}: unit {u:.3}");
        assert!(u >= g, "{name}");
    }
}

/// WP11.18a: the dusk is another time of day than the day: its shadows are at least twice as long. (The
/// colours are held apart by `terrain_readability.rs`.)
#[test]
fn the_low_dusk_is_another_time_of_day_than_the_clear_day() {
    let look = LightLook::embedded();
    let length = |n: &str| {
        let [x, y, z] = look.preset(n).unwrap().light.sun_direction;
        (x * x + z * z).sqrt() / -y
    };
    println!(
        "shadow length per metre of height: clear_day {:.2}, low_dusk {:.2}, grey_day {:.2}",
        length("clear_day"),
        length("low_dusk"),
        length("grey_day")
    );
    assert!(length("low_dusk") >= 2.0 * length("clear_day"));
}

/// The texel density over the zoom range of the game camera (`camera.ron`, a 1024 m map, 1920 x
/// 1080), printed for the PR: the case for one map without cascades.
#[test]
fn texel_density_over_the_zoom_range() {
    let map = shipped();
    let cfg = crate::zoom::CameraSettings::embedded().camera_config(glam::DVec2::splat(1024.0));
    let mut camera = crate::camera::Camera::new(cfg, 1920, 1080);
    camera.set_focus(glam::DVec2::splat(512.0));
    let mut last = 0.0;
    for zoom in [0.0, 0.15, 0.3, 0.5, 0.75, 1.0] {
        camera.set_zoom(zoom);
        let f = fit(camera.view_proj(), SUN, (0.0, 4.0), &map);
        println!(
            "zoom {zoom:4.2}: map side {:6.0} m, texel {:.3} m",
            f.extent, f.texel
        );
        assert!(f.texel >= last, "a texel grows with the zoom");
        last = f.texel;
    }
}

/// With the sun shadow on the blobs keep their place and shape at half the opacity (the shipped
/// `blob_factor` 0.5); off, they are drawn as given.
#[test]
fn the_contact_blobs_are_weaker_under_the_sun_shadow() {
    let look = LightLook::embedded();
    let sun = SunShadow::from_params(&look.preset("day").unwrap().shadow, &look.shadow_map);
    let blob = crate::shadow::ShadowInstance {
        centre: [1.0, 2.0, 3.0, 0.6],
        shape: [0.5, 0.4, 0.1, 0.7],
        colour: [0.1, 0.1, 0.05, 0.0],
        ..Default::default()
    };
    let mut out = Vec::new();
    assert!(blobs_under_the_sun(None, &[blob], &mut out).is_none());
    let drawn = blobs_under_the_sun(Some(&sun), &[blob], &mut out).unwrap();
    assert_eq!(drawn.len(), 1);
    assert_eq!(drawn[0].centre, [1.0, 2.0, 3.0, 0.3]);
    assert_eq!((drawn[0].shape, drawn[0].colour), (blob.shape, blob.colour));
}

/// A sun shadow of strength 0 is off: the blobs are drawn as given (WP11.11c sweep fix).
#[test]
fn a_shadow_of_strength_zero_leaves_the_blobs_as_they_are() {
    let look = LightLook::embedded();
    let mut sun = SunShadow::from_params(&look.preset("day").unwrap().shadow, &look.shadow_map);
    sun.strength = 0.0;
    assert!(!sun.casts());
    let blob = crate::shadow::ShadowInstance {
        centre: [1.0, 2.0, 3.0, 0.6],
        ..Default::default()
    };
    let mut out = Vec::new();
    assert!(blobs_under_the_sun(Some(&sun), &[blob], &mut out).is_none());
}
