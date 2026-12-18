//! WP11.11k: the distance haze on the GPU, on a ground plane, a terrain with a fog of war, a smoke puff and a box.
//!
//! * Off is the old picture bit for bit: no look, `enabled: false`, switched on and off again.
//! * The picture up to the first start (1.5 focus distances) is unchanged bit for bit; at a low pitch (25 degrees,
//!   a camera the game does not have) the haze grows up the screen. At the game's own pitches it is under 2 % at
//!   the top corner by design (`docs/rules/haze_look.md`).
//! * The GPU is the CPU copy `haze::amount` / `haze::colour` / `haze::blend` within 2/255.
//! * The haze does not change with the zoom (the same view at twice the distance, with the focus twice as far).
//! * The shroud of the fog of war is bit for bit the same with the haze on; the explored ground is hazed.
//! * Three states of the composite pass: the occlusion alone is the picture of before (the goldens of
//!   `ao_gpu.rs`), the haze alone is recorded where the occlusion's passes are not (past the fade zoom), and
//!   with both the haze is the same as without the occlusion on flat ground.
//! * A smoke puff at a distance is hazed like the ground at that distance, within 2/255.
//! * A unit at the top edge keeps its colour contrast with the ground it stands on.
//! * Golden `tests/golden/haze_256.png`.
//!
//! Regenerate the golden with `SF_UPDATE_GOLDEN=1 cargo test -p sf_render --test haze_gpu`; the pictures of the PR
//! with `SF_SAVE_SHOTS=<dir>`.

use std::path::PathBuf;

use glam::{Mat4, Vec2, Vec3};
use sf_data::ao_look::AoLook;
use sf_data::haze_look::{EMBEDDED_HAZE_LOOK, HazeLook};
use sf_data::light_look::{HazeColours, LightLook};
use sf_data::map::Map;
use sf_data::smoke_look::SmokeLook;
use sf_render::haze;
use sf_render::image::{self, Rgba8, Tolerance, compare};
use sf_render::scene::{MeshKind, PlaceholderCamera, SceneObject};
use sf_render::smoke::{Flipbook, SmokeInstance};
use sf_render::{GpuOptions, Renderer};

const SIZE: u32 = 256;

const TOLERANCE: Tolerance = Tolerance {
    channel: 12,
    max_ratio: 0.02,
};

fn renderer_of(w: u32, h: u32) -> Renderer {
    renderer_of_msaa(w, h, 1)
}

/// A renderer drawing the scene pass with `msaa` samples (the game ships 4).
fn renderer_of_msaa(w: u32, h: u32, msaa: u32) -> Renderer {
    let mut r = Renderer::headless(w, h, &GpuOptions::software())
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(w, h, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_background([0, 0, 0]);
    if msaa > 1 {
        assert_eq!(r.set_msaa(msaa), msaa, "MSAA {msaa} is supported");
    }
    r
}

fn render_checked(r: &mut Renderer) -> Rgba8 {
    let scope = r
        .gpu()
        .device
        .push_error_scope(sf_render::wgpu::ErrorFilter::Validation);
    let img = r.render_to_image().expect("render");
    if let Some(e) = pollster::block_on(scope.pop()) {
        panic!("wgpu validation error: {e}");
    }
    img
}

fn look() -> HazeLook {
    HazeLook::embedded()
}

/// The `day` preset's haze colours (the file the game reads).
fn colours() -> HazeColours {
    LightLook::embedded().preset("day").unwrap().haze
}

fn ground() -> SceneObject {
    SceneObject {
        mesh: MeshKind::Plane,
        transform: Mat4::from_scale(Vec3::new(4000.0, 1.0, 4000.0)),
        color: [0.2, 0.3, 0.1],
    }
}

fn boxed(x: f32, z: f32, w: f32, h: f32, d: f32, color: [f32; 3]) -> SceneObject {
    SceneObject {
        mesh: MeshKind::Cube,
        transform: Mat4::from_translation(Vec3::new(x, 0.0, z))
            * Mat4::from_scale(Vec3::new(w, h, d)),
        color,
    }
}

/// The view of a camera `dist` metres from `target`, `pitch` degrees above the horizon, looking along -z.
fn view(target: Vec3, dist: f32, pitch: f32) -> Mat4 {
    let p = pitch.to_radians();
    PlaceholderCamera {
        eye: target + Vec3::new(0.0, p.sin(), p.cos()) * dist,
        target,
        fov_y_radians: 45_f32.to_radians(),
    }
    .view_proj(1.0)
}

/// A renderer of `objects` seen by `vp` (the focus `dist` metres away) with the haze of `haze` (`None`: never
/// switched on).
fn scene(objects: &[SceneObject], vp: Mat4, dist: f32, haze: Option<HazeLook>) -> Renderer {
    scene_msaa(objects, vp, dist, haze, 1)
}

fn scene_msaa(
    objects: &[SceneObject],
    vp: Mat4,
    dist: f32,
    haze: Option<HazeLook>,
    msaa: u32,
) -> Renderer {
    let mut r = renderer_of_msaa(SIZE, SIZE, msaa);
    r.set_scene(objects);
    r.set_view_proj(vp);
    r.set_focus_distance(Some(dist));
    r.set_haze_light(colours());
    if haze.is_some() {
        r.set_haze(haze).expect("the haze is taken");
    }
    r
}

fn lin(byte: u8) -> f32 {
    let c = f32::from(byte) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn srgb(l: f32) -> f32 {
    let l = l.clamp(0.0, 1.0);
    let c = if l <= 0.003_130_8 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    c * 255.0
}

fn rgb_lin(img: &Rgba8, x: u32, y: u32) -> Vec3 {
    let p = img.pixel(x, y);
    Vec3::new(lin(p[0]), lin(p[1]), lin(p[2]))
}

fn differing(a: &Rgba8, b: &Rgba8) -> usize {
    a.pixels
        .chunks_exact(4)
        .zip(b.pixels.chunks_exact(4))
        .filter(|(p, q)| p != q)
        .count()
}

fn save(name: &str, img: &Rgba8) {
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        image::write_png(&dir.join(name), img).expect("write shot");
    }
}

/// The world point of the ground (`y = 0`) at pixel `(x, y)` seen by `vp`, and its distance from the eye.
fn ground_point(vp: Mat4, x: u32, y: u32) -> Option<(Vec3, f32)> {
    let inv = vp.inverse();
    let ndc = |z: f32| {
        let p = inv
            * glam::Vec4::new(
                (x as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0,
                1.0 - (y as f32 + 0.5) / SIZE as f32 * 2.0,
                z,
                1.0,
            );
        p.truncate() / p.w
    };
    let (a, b) = (ndc(0.0), ndc(1.0));
    let t = -a.y / (b.y - a.y);
    if !(t > 0.0 && t.is_finite()) {
        return None;
    }
    let p = a + (b - a) * t;
    Some((p, (p - sf_render::surface::eye_from_view_proj(vp)).length()))
}

fn sun_h() -> Vec2 {
    haze::sun_horizontal(Vec3::new(0.5, -0.8, 0.4))
}

// ---------------------------------------------------------------------------------------------

fn off_check(msaa: u32) {
    let vp = view(Vec3::ZERO, 14.0, 45.0);
    let objects = [ground(), boxed(2.0, -3.0, 1.0, 1.0, 1.0, [0.5, 0.2, 0.2])];
    // A smoke puff in the picture too: the smoke keys on the haze uniform, which must be zero again after the haze
    // was on and off (WP11.11k sweep).
    let with_puff = |mut r: Renderer| {
        let smoke_look = SmokeLook::embedded();
        let book = Flipbook::placeholder(&smoke_look.placeholder);
        r.set_smoke_flipbook(&book, &smoke_look).unwrap();
        r.set_smoke(&[SmokeInstance {
            position_size: [0.0, 1.0, -2.0, 6.0],
            tint: [0.5, 0.5, 0.5, 1000.0],
            anim: [5.0, 0.0, 0.0, 0.0],
        }]);
        r
    };
    let base = render_checked(&mut with_puff(scene_msaa(&objects, vp, 14.0, None, msaa)));
    // No look, a look that is off, switched on and off again.
    let mut r = with_puff(scene_msaa(&objects, vp, 14.0, None, msaa));
    r.set_haze(None).unwrap();
    assert!(base.pixels == render_checked(&mut r).pixels, "no look");
    let off = HazeLook::parse(&EMBEDDED_HAZE_LOOK.replacen("enabled: true", "enabled: false", 1))
        .unwrap();
    r.set_haze(Some(off)).unwrap();
    assert!(r.haze_look().is_none());
    assert!(
        base.pixels == render_checked(&mut r).pixels,
        "enabled: false"
    );
    r.set_haze(Some(look())).unwrap();
    assert!(r.haze_look().is_some());
    // At the game's pitch the haze is under 2 % (by design); the focus is given short so that it is seen.
    r.set_focus_distance(Some(5.0));
    let on = render_checked(&mut r);
    assert!(differing(&base, &on) > 1000, "the haze is seen");
    r.set_focus_distance(Some(14.0));
    r.set_haze(None).unwrap();
    assert!(
        base.pixels == render_checked(&mut r).pixels,
        "switched off again"
    );
    // A camera without a focus (looking at the sky) hazes nothing either.
    r.set_haze(Some(look())).unwrap();
    r.set_focus_distance(None);
    r.set_view_proj(
        PlaceholderCamera {
            eye: Vec3::new(0.0, 5.0, 0.0),
            target: Vec3::new(0.0, 9.0, -10.0),
            fov_y_radians: 45_f32.to_radians(),
        }
        .view_proj(1.0),
    );
    let sky = render_checked(&mut r);
    r.set_haze(None).unwrap();
    assert!(
        sky.pixels == render_checked(&mut r).pixels,
        "no focus, no haze"
    );
}

#[test]
fn off_is_the_old_picture_bit_for_bit() {
    off_check(1);
}

#[test]
fn off_is_the_old_picture_bit_for_bit_under_msaa_4() {
    off_check(4);
}

#[test]
fn the_picture_up_to_the_first_start_is_unchanged_and_far_ground_is_not() {
    let vp = view(Vec3::ZERO, 14.0, 25.0);
    let off = render_checked(&mut scene(&[ground()], vp, 14.0, None));
    let on = render_checked(&mut scene(&[ground()], vp, 14.0, Some(look())));
    let (mut near, mut far) = (0, 0);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let Some((_, d)) = ground_point(vp, x, y) else {
                continue;
            };
            let u = d / 14.0;
            if u <= look().near.start {
                assert_eq!(off.pixel(x, y), on.pixel(x, y), "({x}, {y}) at u {u}");
                near += 1;
            } else if u > 3.0 {
                assert_ne!(off.pixel(x, y), on.pixel(x, y), "({x}, {y}) at u {u}");
                far += 1;
            }
        }
    }
    assert!(
        near > 10_000 && far > 5_000,
        "{near} near, {far} far pixels"
    );
}

#[test]
fn the_haze_grows_up_the_screen_at_a_low_pitch_and_the_gpu_is_the_cpu_copy() {
    gpu_is_cpu(1);
}

#[test]
fn the_gpu_is_the_cpu_copy_under_msaa_4() {
    gpu_is_cpu(4);
}

fn gpu_is_cpu(msaa: u32) {
    let (dist, pitch) = (14.0, 25.0);
    let vp = view(Vec3::ZERO, dist, pitch);
    let off = render_checked(&mut scene_msaa(&[ground()], vp, dist, None, msaa));
    let on = render_checked(&mut scene_msaa(&[ground()], vp, dist, Some(look()), msaa));
    let (l, c) = (look(), colours());
    let mut last = -1.0_f32;
    let mut worst = 0.0_f32;
    let mut top = 0.0_f32;
    for y in (0..SIZE).rev() {
        let x = SIZE / 2;
        let Some((p, d)) = ground_point(vp, x, y) else {
            continue;
        };
        let h = haze::amount(&l, d, dist, p.y);
        let eye = sf_render::surface::eye_from_view_proj(vp);
        let view_h = (Vec2::new(p.x, p.z) - Vec2::new(eye.x, eye.z)).normalize_or_zero();
        let hc = haze::colour(&l, &c, view_h, sun_h(), h);
        let expect = haze::blend(rgb_lin(&off, x, y), hc, h);
        let got = on.pixel(x, y);
        for (ch, e) in [expect.x, expect.y, expect.z].into_iter().enumerate() {
            worst = worst.max((srgb(e) - f32::from(got[ch])).abs());
        }
        // Rows from the bottom up: the shift of the picture towards the haze grows.
        let shift: f32 = (0..3)
            .map(|ch| (f32::from(got[ch]) - f32::from(off.pixel(x, y)[ch])).abs())
            .sum();
        if y < SIZE - 1 && d / dist > 1.5 {
            assert!(shift >= last - 1.0, "row {y}: shift {shift} after {last}");
            last = last.max(shift);
        }
        top = top.max(h);
    }
    println!(
        "worst channel difference from the CPU copy {worst:.2}/255, top of the screen haze {top:.3}"
    );
    assert!(worst <= 2.0, "GPU against CPU copy: {worst}/255");
    assert!(top > 0.3, "the top of the screen is hazed: {top}");
    save("haze_pitch25_off.png", &off);
    save("haze_pitch25_on.png", &on);
}

#[test]
fn the_haze_is_the_same_at_every_zoom() {
    // The same view from twice as far with the focus twice as far: the picture is the same.
    let near = render_checked(&mut scene(
        &[ground()],
        view(Vec3::ZERO, 14.0, 45.0),
        14.0,
        Some(look()),
    ));
    let far = render_checked(&mut scene(
        &[ground()],
        view(Vec3::ZERO, 28.0, 45.0),
        28.0,
        Some(look()),
    ));
    let diff = compare(&near, &far, 2).expect("same size");
    assert!(
        diff.differing < 40,
        "{} pixels differ by more than 2",
        diff.differing
    );
    // And with the focus at the old distance (metres, not focus units) it is not the same: the focus scales.
    let mut wrong = scene(
        &[ground()],
        view(Vec3::ZERO, 28.0, 45.0),
        14.0,
        Some(look()),
    );
    assert!(differing(&far, &render_checked(&mut wrong)) > 10_000);
}

fn test_map() -> Map {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/test64");
    Map::load(&dir).expect("committed test map loads")
}

fn map_view(map: &Map) -> (Mat4, f32) {
    let cfg = sf_render::CameraConfig {
        map_size: sf_render::camera::DVec2::new(f64::from(map.width()), f64::from(map.height())),
        far_margin: 0.25,
        ..sf_render::CameraConfig::default()
    };
    let mut c = sf_render::Camera::new(cfg, SIZE, SIZE);
    c.set_zoom(0.0);
    c.set_focus(sf_render::camera::DVec2::new(32.0, 40.0));
    (c.view_proj(), c.distance() as f32)
}

fn fog_of(r: &Renderer, explored: bool) -> Vec<u8> {
    let (w, h) = r.fog_size().unwrap();
    let words = vec![if explored { u64::MAX } else { 0 }; (w * h).div_ceil(64) as usize];
    sf_render::fog::texels(w, h, &words, &words, 0)
}

#[test]
fn the_shroud_is_the_same_with_the_haze_on_and_explored_ground_is_hazed() {
    let map = test_map();
    let (vp, dist) = map_view(&map);
    let shading = sf_render::FogShading {
        dim: 0.5,
        tint: [0.1, 0.1, 0.12],
        shroud: [0.02, 0.02, 0.03],
    };
    let picture = |haze: Option<HazeLook>, explored: bool| {
        let mut r = renderer_of(SIZE, SIZE);
        r.set_terrain(&map);
        r.set_view_proj(vp);
        // The focus is given short, so that the ground in view is in haze (the game's own is under 2 %).
        r.set_focus_distance(Some(dist * 0.3));
        r.set_haze_light(colours());
        r.set_haze(haze).unwrap();
        let texels = fog_of(&r, explored);
        assert!(r.set_fog(r.fog_size().unwrap(), &texels, shading));
        render_checked(&mut r)
    };
    let shroud_off = picture(None, false);
    let shroud_on = picture(Some(look()), false);
    assert!(
        shroud_off.pixels == shroud_on.pixels,
        "{} pixels of the shroud change with the haze",
        differing(&shroud_off, &shroud_on)
    );
    let seen_off = picture(None, true);
    let seen_on = picture(Some(look()), true);
    let n = differing(&seen_off, &seen_on);
    assert!(n > 2_000, "explored ground is hazed: {n} pixels");
    save("haze_test64_off.png", &seen_off);
    save("haze_test64_on.png", &seen_on);
}

#[test]
fn the_fog_map_of_the_haze_follows_a_new_terrain_and_a_cleared_fog() {
    let map = test_map();
    let (vp, dist) = map_view(&map);
    let mut r = renderer_of(SIZE, SIZE);
    r.set_view_proj(vp);
    r.set_focus_distance(Some(dist));
    r.set_haze(Some(look())).unwrap();
    // Without a fog image the whole terrain counts as explored.
    r.set_terrain(&map);
    let plain = render_checked(&mut r);
    let shading = sf_render::FogShading {
        dim: 0.5,
        tint: [0.1, 0.1, 0.12],
        shroud: [0.02, 0.02, 0.03],
    };
    let texels = fog_of(&r, false);
    assert!(r.set_fog(r.fog_size().unwrap(), &texels, shading));
    r.clear_fog();
    let cleared = render_checked(&mut r);
    assert!(
        plain.pixels == cleared.pixels,
        "a cleared fog hazes as before it"
    );
    // The terrain again (a new match): the explored map is the new one's, hazed as without a fog.
    r.set_terrain(&map);
    assert!(plain.pixels == render_checked(&mut r).pixels);
}

// ---------------------------------------------------------------------------------------------
// The three states of the composite pass

/// One picture of `objects` with the haze and the occlusion as given, and the passes it recorded: (occlusion
/// passes, haze passes). The renderer is dropped before this returns (a few devices at once are slow).
fn shot_with(
    objects: &[SceneObject],
    vp: Mat4,
    dist: f32,
    haze: Option<HazeLook>,
    ao: bool,
) -> (Rgba8, (u32, u32)) {
    shot_with_msaa(objects, vp, dist, haze, ao, 1)
}

fn shot_with_msaa(
    objects: &[SceneObject],
    vp: Mat4,
    dist: f32,
    haze: Option<HazeLook>,
    ao: bool,
    msaa: u32,
) -> (Rgba8, (u32, u32)) {
    let mut r = scene_msaa(objects, vp, dist, haze, msaa);
    if ao {
        r.set_ao(Some(AoLook::embedded())).unwrap();
    }
    let img = render_checked(&mut r);
    let s = r.draw_stats();
    (img, (s.ao_passes, s.haze_passes))
}

#[test]
fn the_haze_alone_is_recorded_where_the_occlusion_is_not_and_the_occlusion_alone_adds_none() {
    three_states(1);
}

#[test]
fn the_three_states_of_the_composite_under_msaa_4() {
    three_states(4);
}

fn three_states(msaa: u32) {
    // Far zoom (300 m at pitch 45, the occlusion's radius is a few pixels): its passes are skipped.
    let far_vp = view(Vec3::ZERO, 300.0, 45.0);
    let near_vp = view(Vec3::ZERO, 14.0, 45.0);
    let passes = |vp, dist, haze: Option<HazeLook>, ao| {
        shot_with_msaa(&[ground()], vp, dist, haze, ao, msaa).1
    };
    assert_eq!(
        passes(far_vp, 300.0, Some(look()), true),
        (0, 1),
        "far, both on"
    );
    // Close: the occlusion's five passes, the haze rides on the composite (no pass of its own).
    assert_eq!(
        passes(near_vp, 14.0, Some(look()), true),
        (sf_render::ao::PASSES, 0),
        "near, both on"
    );
    // The occlusion without the haze: five passes, and no haze pass.
    assert_eq!(
        passes(near_vp, 14.0, None, true),
        (sf_render::ao::PASSES, 0),
        "near, occlusion only"
    );
    // The haze without the occlusion: its own pass, near and far.
    assert_eq!(passes(near_vp, 14.0, Some(look()), false), (0, 1));
    // Neither: nothing recorded.
    assert_eq!(passes(far_vp, 300.0, None, false), (0, 0));
}

#[test]
fn with_both_the_haze_on_flat_ground_is_the_haze_alone_and_the_occlusion_alone_is_the_old_picture()
{
    let vp = view(Vec3::ZERO, 14.0, 45.0);
    let objects = [ground()];
    // The occlusion on flat ground is 1: with the haze on, the picture is that of the haze alone.
    let (haze_only, _) = shot_with(&objects, vp, 14.0, Some(look()), false);
    let (both, stats) = shot_with(&objects, vp, 14.0, Some(look()), true);
    assert_eq!(stats.0, sf_render::ao::PASSES);
    let diff = compare(&haze_only, &both, 1).expect("same size");
    assert_eq!(diff.differing, 0, "{} pixels differ", diff.differing);
    // The occlusion alone, with the haze never set or switched off again, is bit for bit the same.
    let (ao_only, _) = shot_with(&objects, vp, 14.0, None, true);
    let mut r = scene(&objects, vp, 14.0, Some(look()));
    r.set_ao(Some(AoLook::embedded())).unwrap();
    r.set_haze(None).unwrap();
    assert!(ao_only.pixels == render_checked(&mut r).pixels);
}

#[test]
fn a_box_in_the_haze_is_darkened_at_its_foot_and_hazed_like_its_ground() {
    // Both at once: the occlusion darkens the foot of the box and the haze shifts both towards its colour.
    let vp = view(Vec3::new(0.0, 0.0, -6.0), 14.0, 45.0);
    let objects = [ground(), boxed(0.0, -8.0, 1.6, 2.4, 1.6, [0.5, 0.45, 0.4])];
    let (ao_img, _) = shot_with(&objects, vp, 14.0, None, true);
    // The focus is given short, so that the ground in view is in haze.
    let (both_img, _) = shot_with(&objects, vp, 7.0, Some(look()), true);
    assert!(differing(&ao_img, &both_img) > 1000);
    save("haze_and_ao.png", &both_img);
}

// ---------------------------------------------------------------------------------------------
// Smoke

#[test]
fn a_smoke_puff_at_a_distance_is_hazed_like_the_ground_at_that_distance() {
    let map = test_map();
    let (vp, eye_dist) = map_view(&map);
    // The focus is given shorter than the camera's, so that the middle of the screen is already in haze.
    let dist = eye_dist * 0.2;
    let l = look();
    // A big opaque puff on the far side of the view (its middle is hazed once, as a whole).
    // The row of the middle of the map whose ground lands nearest to 60 pixels from the top of the picture.
    let row_y = |z: f32| {
        let p = Vec3::new(32.0, map.height_at(32.0, z) + 3.0, z);
        let c = vp * p.extend(1.0);
        (0.5 - c.y / c.w * 0.5) * SIZE as f32
    };
    let z = (0..640)
        .map(|i| i as f32 * 0.1)
        .min_by(|a, b| {
            (row_y(*a) - 60.0)
                .abs()
                .total_cmp(&(row_y(*b) - 60.0).abs())
        })
        .unwrap();
    let at = Vec3::new(32.0, map.height_at(32.0, z) + 3.0, z);
    let puff = SmokeInstance {
        position_size: [at.x, at.y, at.z, 10.0],
        tint: [0.5, 0.5, 0.5, 1000.0],
        anim: [5.0, 0.0, 0.0, 0.0],
    };
    let smoke_look = SmokeLook::embedded();
    let book = Flipbook::placeholder(&smoke_look.placeholder);
    let shot = |haze: Option<HazeLook>| {
        let mut r = renderer_of(SIZE, SIZE);
        r.set_terrain(&map);
        r.set_view_proj(vp);
        r.set_focus_distance(Some(dist));
        r.set_haze_light(colours());
        r.set_haze(haze).unwrap();
        r.set_smoke_flipbook(&book, &smoke_look).unwrap();
        r.set_smoke(&[puff]);
        render_checked(&mut r)
    };
    let off = shot(None);
    let on = shot(Some(l));
    // The puff's middle on the screen.
    let c = vp * at.extend(1.0);
    let (px, py) = (
        ((c.x / c.w * 0.5 + 0.5) * SIZE as f32) as u32,
        ((0.5 - c.y / c.w * 0.5) * SIZE as f32) as u32,
    );
    let eye = sf_render::surface::eye_from_view_proj(vp);
    assert!(
        (10..SIZE - 10).contains(&py),
        "the puff is in the picture: ({px}, {py})"
    );
    let h = haze::amount(&l, (at - eye).length(), dist, at.y);
    assert!(h > 0.1, "the puff stands in haze: {h}");
    let view_h = (Vec2::new(at.x, at.z) - Vec2::new(eye.x, eye.z)).normalize_or_zero();
    let hc = haze::colour(&l, &colours(), view_h, sun_h(), h);
    let expect = haze::blend(rgb_lin(&off, px, py), hc, h);
    let got = on.pixel(px, py);
    let worst = [expect.x, expect.y, expect.z]
        .into_iter()
        .enumerate()
        .map(|(ch, e)| (srgb(e) - f32::from(got[ch])).abs())
        .fold(0.0, f32::max);
    println!("smoke puff at haze {h:.3}: worst channel difference {worst:.2}/255");
    assert!(
        worst <= 2.0,
        "puff at ({px}, {py}): {worst}/255, {:?} against {:?}",
        got,
        srgb(expect.x)
    );
    save("haze_smoke_off.png", &off);
    save("haze_smoke_on.png", &on);
}

// ---------------------------------------------------------------------------------------------
// Readability at the top edge

#[test]
fn a_unit_in_the_haze_keeps_its_colour_contrast_by_the_haze_it_takes() {
    // A team-red box on the grass at the top of the screen. The haze takes a share `h` of the difference between
    // the unit and the ground (both move towards one colour): the contrast left is `1 - h` of it, and at the haze
    // of the nearest zoom's top corner (0.019) that is within 2 % (the byte rounding of the picture).
    let vp = view(Vec3::ZERO, 14.0, 45.0);
    let (x, z) = (0.0, -9.5);
    let objects = [ground(), boxed(x, z, 1.6, 0.8, 1.6, [0.60, 0.10, 0.08])];
    let project = |p: Vec3| {
        let c = vp * p.extend(1.0);
        (
            ((c.x / c.w * 0.5 + 0.5) * SIZE as f32) as u32,
            ((0.5 - c.y / c.w * 0.5) * SIZE as f32) as u32,
        )
    };
    let unit = project(Vec3::new(x, 0.8, z));
    let grass = project(Vec3::new(x + 3.0, 0.0, z));
    let contrast =
        |img: &Rgba8| (rgb_lin(img, unit.0, unit.1) - rgb_lin(img, grass.0, grass.1)).length();
    let eye = sf_render::surface::eye_from_view_proj(vp);
    let off = render_checked(&mut scene(&objects, vp, 14.0, None));
    let before = contrast(&off);
    assert!(before > 0.05, "the box is seen: {before}");
    // The focus given 0.8 and 0.35 of the camera's: the haze at the unit is about the corner's, and a heavy one.
    for (focus, heavy) in [(11.2, false), (4.9, true)] {
        let on = render_checked(&mut scene(&objects, vp, focus, Some(look())));
        let h = haze::amount(&look(), (Vec3::new(x, 0.8, z) - eye).length(), focus, 0.8);
        let kept = contrast(&on) / before;
        println!(
            "focus {focus}: haze {h:.3} at the unit, contrast kept {kept:.3} (1 - h = {:.3})",
            1.0 - h
        );
        assert!(
            kept <= 1.0,
            "the haze takes contrast, never adds it: {kept}"
        );
        // The ground beside the unit is at nearly the same haze: the unit keeps `1 - h` of its contrast, within
        // the haze's own difference between the two points and the 8-bit picture.
        assert!(
            kept >= (1.0 - h) - 0.03 && kept <= (1.0 - h) + 0.03,
            "kept {kept} against 1 - {h}"
        );
        if !heavy {
            assert!(h < 0.04, "{h}");
            assert!(kept >= 0.95, "{kept}");
        } else {
            assert!(h > 0.08, "{h}");
            save("haze_top_edge_heavy.png", &on);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Golden

fn golden(name: &str, actual: &Rgba8) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os("SF_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        image::write_png(&path, actual).expect("write golden");
        return;
    }
    let golden = image::read_png(&path).expect("golden (SF_UPDATE_GOLDEN=1 makes it)");
    let diff = compare(actual, &golden, TOLERANCE.channel).expect("same size");
    println!(
        "{name}: {} of {} pixels differ, max channel {}",
        diff.differing, diff.total, diff.max_channel
    );
    assert!(diff.within(TOLERANCE), "{name}");
}

#[test]
fn the_hazed_scene_matches_the_golden() {
    let vp = view(Vec3::new(0.0, 0.0, -2.0), 18.0, 30.0);
    let objects = [
        ground(),
        boxed(-2.0, -6.0, 1.6, 1.2, 1.6, [0.5, 0.45, 0.4]),
        boxed(2.5, -12.0, 2.4, 1.0, 1.4, [0.60, 0.10, 0.08]),
        boxed(0.5, -22.0, 1.0, 6.0, 1.0, [0.4, 0.4, 0.45]),
    ];
    let mut r = scene(&objects, vp, 18.0, Some(look()));
    r.set_ao(Some(AoLook::embedded())).unwrap();
    let img = render_checked(&mut r);
    save("haze_golden.png", &img);
    golden("haze_256.png", &img);
}
