//! WP11.11k: the distance haze on the GPU, on a ground plane, a terrain with a fog of war, a smoke puff and a box.
//!
//! * Off is the old picture bit for bit: no look, `enabled: false`, switched on and off again.
//! * The tests of the mechanism use a fixed look with haze at every camera (`HazeLook::test_look`). The shipped
//!   look hazes no screen of the game and records nothing there (WP11.18b); a low camera (25 degrees) keeps it.
//! * The picture up to the first start is unchanged bit for bit; at a low pitch the haze grows up the screen.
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

/// The fixed look of the tests of the mechanism (WP11.18b): haze at every camera of the game, whatever
/// `haze_look.ron` ships. A test about the shipped picture calls `HazeLook::embedded()` itself.
fn look() -> HazeLook {
    HazeLook::test_look()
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
    gpu_is_cpu(1, look());
}

/// WP11.18b: a low camera (pitch 25, up to 9 focus distances) keeps the shipped haze, and it is the CPU copy's.
#[test]
fn the_shipped_haze_stays_for_a_low_camera_and_is_the_cpu_copy() {
    gpu_is_cpu(1, HazeLook::embedded());
    let at_6 = haze::amount(&HazeLook::embedded(), 6.0, 1.0, 0.0);
    assert!((at_6 - 0.2517).abs() < 5e-4, "{at_6}");
}

#[test]
fn the_gpu_is_the_cpu_copy_under_msaa_4() {
    gpu_is_cpu(4, look());
}

fn gpu_is_cpu(msaa: u32, l: HazeLook) {
    let (dist, pitch) = (14.0, 25.0);
    let vp = view(Vec3::ZERO, dist, pitch);
    let off = render_checked(&mut scene_msaa(&[ground()], vp, dist, None, msaa));
    let on = render_checked(&mut scene_msaa(&[ground()], vp, dist, Some(l), msaa));
    let c = colours();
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
    // One renderer draws the four pictures (its setup is most of the run time), the first one again at the end.
    let mut r = renderer_of(SIZE, SIZE);
    r.set_terrain(&map);
    r.set_view_proj(vp);
    // The focus is given short, so that the ground in view is in haze (the game's own is under 2 %).
    r.set_focus_distance(Some(dist * 0.3));
    r.set_haze_light(colours());
    let mut picture = |haze: Option<HazeLook>, explored: bool| {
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
    // The ground is explored while the haze is on, so the haze's own copy of the fog map must follow live.
    let seen_on = picture(Some(look()), true);
    let seen_off = picture(None, true);
    let n = differing(&seen_off, &seen_on);
    assert!(n > 2_000, "explored ground is hazed: {n} pixels");
    assert!(
        picture(None, false).pixels == shroud_off.pixels,
        "the first picture drawn again differs, a state leaked between the pictures"
    );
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
    three_states(1, look(), 1);
}

/// WP11.18b: at pitch 45 the shipped look reaches nothing on the screen: no haze pass in any of the three states.
#[test]
fn the_shipped_look_records_no_haze_pass_at_a_pitch_of_the_game() {
    three_states(1, HazeLook::embedded(), 0);
}

#[test]
fn the_three_states_of_the_composite_under_msaa_4() {
    three_states(4, look(), 1);
}

/// `hazed`: the haze passes of a frame with `look` and without the occlusion.
fn three_states(msaa: u32, look: HazeLook, hazed: u32) {
    // Far zoom (300 m at pitch 45, the occlusion's radius is a few pixels): its passes are skipped.
    let far_vp = view(Vec3::ZERO, 300.0, 45.0);
    let near_vp = view(Vec3::ZERO, 14.0, 45.0);
    // One renderer records the five frames (its setup is most of the run time), the first one again at the end.
    let mut r = scene_msaa(&[ground()], far_vp, 300.0, None, msaa);
    let mut frame = |vp, dist, haze: Option<HazeLook>, ao: bool| {
        r.set_view_proj(vp);
        r.set_focus_distance(Some(dist));
        r.set_haze(haze).expect("the haze is taken");
        r.set_ao(ao.then(AoLook::embedded)).unwrap();
        let img = render_checked(&mut r);
        let s = r.draw_stats();
        (img, (s.ao_passes, s.haze_passes))
    };
    let first = frame(far_vp, 300.0, Some(look), true);
    let mut passes_of = |vp, dist, haze: Option<HazeLook>, ao: bool| frame(vp, dist, haze, ao).1;
    assert_eq!(first.1, (0, hazed), "far, both on");
    // Close: the occlusion's five passes, the haze rides on the composite (no pass of its own).
    assert_eq!(
        passes_of(near_vp, 14.0, Some(look), true),
        (sf_render::ao::PASSES, 0),
        "near, both on"
    );
    // The occlusion without the haze: five passes, and no haze pass.
    assert_eq!(
        passes_of(near_vp, 14.0, None, true),
        (sf_render::ao::PASSES, 0),
        "near, occlusion only"
    );
    // The haze without the occlusion: its own pass, near and far.
    assert_eq!(passes_of(near_vp, 14.0, Some(look), false), (0, hazed));
    // Neither: nothing recorded.
    assert_eq!(passes_of(far_vp, 300.0, None, false), (0, 0));
    // The bookend: the first frame again records the same passes.
    let again = frame(far_vp, 300.0, Some(look), true);
    assert_eq!(again.1, (0, hazed), "far, both on, drawn again");
    assert!(
        again.0.pixels == first.0.pixels,
        "the first picture drawn again differs, a state leaked between the frames"
    );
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
    // the unit and the ground (both move towards one colour): the contrast left is `1 - h` of it; at a light haze
    // (under 0.04) that is within 5 %. The box is a static mesh, hazed like a structure (WP11.11k-2: units are not,
    // `the_island_keeps_a_unit_and_its_ground_clear_bit_for_bit`).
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
    // The focus given 1.4 and 0.35 of the camera's: a light haze at the box (u about 1.1), and a heavy one.
    for (focus, heavy) in [(19.5, false), (4.9, true)] {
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

// ---------------------------------------------------------------------------------------------
// WP11.11k-2: the haze mask and the clear islands round units (docs/rules/haze_look.md).
//
// A unit (a cube drawn as a unit, with its contact shadow) stands on the test64 terrain near the top of the screen of
// the game camera at its nearest zoom, where the shipped haze is about 0.2. Each pixel is put on the ground by
// marching its ray over the map's heights, and the island's value there is the CPU copy `haze_mask::island_value`.

/// The world point of pixel `(x, y)` on the terrain of `map`, by marching the ray over the heights.
fn terrain_point(map: &Map, vp: Mat4, x: u32, y: u32) -> Option<Vec3> {
    let inv = vp.inverse();
    let at = |z: f32| {
        let p = inv
            * glam::Vec4::new(
                (x as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0,
                1.0 - (y as f32 + 0.5) / SIZE as f32 * 2.0,
                z,
                1.0,
            );
        p.truncate() / p.w
    };
    let eye = sf_render::surface::eye_from_view_proj(vp);
    let dir = (at(1.0) - eye).normalize();
    let above = |t: f32| {
        let p = eye + dir * t;
        p.y - map.height_at(p.x, p.z)
    };
    let mut t = 0.0;
    while t < 400.0 {
        if above(t + 0.5) < 0.0 {
            let (mut lo, mut hi) = (t, t + 0.5);
            for _ in 0..24 {
                let mid = 0.5 * (lo + hi);
                if above(mid) < 0.0 {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            return Some(eye + dir * hi);
        }
        t += 0.5;
    }
    None
}

/// Where the test unit stands: the ground under pixel (128, 40), near the top edge.
/// (The picture: `SF_SAVE_SHOTS=<dir>`, `haze_island_msaa1_on.png`.)
fn unit_spot(map: &Map, vp: Mat4) -> Vec3 {
    terrain_point(map, vp, 128, 40).expect("the top of the screen is on the map")
}

/// What is drawn round the test unit: nothing, the unit (a 2.0 x 1.2 x 1.4 cube in the units' pipeline with its
/// contact shadow), or its contact shadow and a static box of the same size in place of the unit.
#[derive(Clone, Copy, PartialEq)]
enum Round {
    Nothing,
    Unit,
    StaticBox,
    /// The unit, and a cutout tree card (3 x 3 m, facing the camera) standing on its spot over it.
    UnitAndTree,
}

/// The contact shadow of the test unit (the production `shadow::make`).
fn unit_shadow(map: &Map, at: Vec3) -> sf_render::shadow::ShadowInstance {
    let look = sf_data::shadow_look::ShadowLook::embedded();
    let half =
        sf_render::shadow::half_extents(&look, sf_render::shadow::ShadowClass::Vehicle, [2.0, 1.4]);
    let corners = sf_render::shadow::CORNERS
        .map(|[a, c]| map.height_at(at.x + a * half[0], at.z + c * half[1]));
    sf_render::shadow::make(
        &look,
        &sf_render::shadow::ShadowSpec {
            class: sf_render::shadow::ShadowClass::Vehicle,
            centre: [at.x, map.height_at(at.x, at.z), at.z],
            steps: 0.0,
            footprint: [2.0, 1.4],
            corners,
            weight: 1.0,
        },
    )
    .expect("shadows are on")
}

/// How the renderer of the island scene is made (WP11.11t step 6): its samples, the occlusion on (the composite's
/// `fs_both` reads the mask), and whether the samples or the size were changed on a live renderer that had drawn
/// a picture already (`set_msaa` and `resize` make the mask anew; every pass reading it must see the new one).
#[derive(Clone, Copy, Debug)]
struct Setup {
    msaa: u32,
    ao: bool,
    /// Made with one sample, drawn once, then `set_msaa(msaa)`.
    live_msaa: bool,
    /// Made at 160 x 120, drawn once, then `resize(SIZE, SIZE)`.
    resized: bool,
}

impl Setup {
    fn plain(msaa: u32) -> Self {
        Setup {
            msaa,
            ao: false,
            live_msaa: false,
            resized: false,
        }
    }
}

/// Put what is drawn round the unit on a live renderer of [`island_scene_with`] to `round`, whatever was there
/// before (the tree card's instance is emptied, not its mesh). A renderer that draws several pictures shares its
/// setup, which is most of the run time (`docs/progress.md`, WP0.114b); every test that does so draws its first
/// picture again at the end and asserts it is the same bit for bit. That shows a state that this does not reset
/// only if the first picture lacks it; a test that starts with the unit also counts what the empty pictures draw.
fn set_round(r: &mut Renderer, map: &Map, vp: Mat4, round: Round) {
    let at = unit_spot(map, vp);
    let model = Mat4::from_translation(Vec3::new(at.x, map.height_at(at.x, at.z), at.z))
        * Mat4::from_scale(Vec3::new(2.0, 1.2, 1.4));
    let unit = matches!(round, Round::Unit | Round::UnitAndTree);
    let one = [sf_render::scene::Instance {
        model: model.to_cols_array_2d(),
        color: [0.60, 0.10, 0.08, 1.0],
    }];
    r.set_instances(MeshKind::Cube, if unit { &one } else { &[] });
    if round == Round::StaticBox {
        r.set_scene(&[SceneObject {
            mesh: MeshKind::Cube,
            transform: model,
            color: [0.60, 0.10, 0.08],
        }]);
    } else {
        r.set_scene(&[]);
    }
    if round == Round::Nothing {
        r.set_shadows(&[]);
    } else {
        r.set_shadows(&[unit_shadow(map, at)]);
    }
    let tree = sf_render::model::MeshId(sf_render::model::BUILTIN_MESHES as u16);
    if round == Round::UnitAndTree {
        put_tree(r, vp, Vec3::new(at.x, map.height_at(at.x, at.z), at.z));
    } else {
        r.set_mesh_instances(tree, &[]);
    }
}

fn island_scene(msaa: u32, haze: Option<HazeLook>, round: Round) -> (Renderer, Mat4, Map) {
    island_scene_with(Setup::plain(msaa), haze, round)
}

fn island_scene_with(setup: Setup, haze: Option<HazeLook>, round: Round) -> (Renderer, Mat4, Map) {
    let map = test_map();
    let (vp, dist) = map_view(&map);
    let (w, h) = if setup.resized {
        (160, 120)
    } else {
        (SIZE, SIZE)
    };
    let mut r = renderer_of_msaa(w, h, if setup.live_msaa { 1 } else { setup.msaa });
    r.set_terrain(&map);
    r.set_view_proj(vp);
    // The focus given at half the camera's, so that the whole picture is in a heavy haze (the camera of this map is
    // steeper than the game's).
    r.set_focus_distance(Some(dist * 0.5));
    r.set_haze_light(colours());
    let at = unit_spot(&map, vp);
    let model = Mat4::from_translation(Vec3::new(at.x, map.height_at(at.x, at.z), at.z))
        * Mat4::from_scale(Vec3::new(2.0, 1.2, 1.4));
    match round {
        Round::Nothing => {}
        Round::Unit | Round::UnitAndTree => {
            r.set_instances(
                MeshKind::Cube,
                &[sf_render::scene::Instance {
                    model: model.to_cols_array_2d(),
                    color: [0.60, 0.10, 0.08, 1.0],
                }],
            );
            r.set_shadows(&[unit_shadow(&map, at)]);
        }
        Round::StaticBox => {
            r.set_scene(&[SceneObject {
                mesh: MeshKind::Cube,
                transform: model,
                color: [0.60, 0.10, 0.08],
            }]);
            r.set_shadows(&[unit_shadow(&map, at)]);
        }
    }
    if round != Round::StaticBox {
        r.set_scene(&[]);
    }
    if round == Round::UnitAndTree {
        put_tree(&mut r, vp, Vec3::new(at.x, map.height_at(at.x, at.z), at.z));
    }
    if setup.ao {
        r.set_ao(Some(AoLook::embedded())).unwrap();
    }
    if haze.is_some() {
        r.set_haze(haze).unwrap();
    }
    if setup.live_msaa || setup.resized {
        // A picture first, so that every pass has made its bind groups with the old targets.
        render_checked(&mut r);
        if setup.resized {
            r.resize(SIZE, SIZE);
        }
        if setup.live_msaa {
            assert_eq!(r.set_msaa(setup.msaa), setup.msaa, "{setup:?}");
        }
    }
    (r, vp, map)
}

/// The island's value at the ground of every pixel (`None` off the map), at `scale` times the distance from the
/// unit (a margin: 1.25 asks for pixels well inside the flat part, 0.75 for pixels well outside the outer edge).
fn island_at(map: &Map, vp: Mat4, points: &[Option<Vec3>], scale: f32) -> Vec<Option<f32>> {
    let at = unit_spot(map, vp);
    let half = unit_shadow(map, at).shape;
    points
        .iter()
        .map(|p| {
            let p = (*p)?;
            Some(sf_render::haze_mask::island_value(
                &look(),
                [half[0], half[1]],
                [(p.x - at.x) * scale, (p.z - at.z) * scale],
            ))
        })
        .collect()
}

fn island_exact(msaa: u32) {
    island_exact_with(Setup::plain(msaa));
}

fn island_exact_with(setup: Setup) {
    let msaa = setup.msaa;
    // One renderer draws the four pictures (its setup is most of the run time), the first one again at the end:
    // haze on with the unit (made, drawn once and moved on to its samples or size as `setup` says), the empty
    // scene hazed, the empty scene clear, the unit clear. The haze is on before the live change, so the mask the
    // change makes anew is the one the hazed pictures read.
    let (mut r, vp, map) = island_scene_with(setup, Some(look()), Round::Unit);
    let on = render_checked(&mut r);
    let s = r.draw_stats();
    assert_eq!(
        (s.shadow_instances, s.haze_island_instances),
        (1, 1),
        "{setup:?}: the unit's shadow and island"
    );
    if setup.ao {
        // The occlusion's passes ran, so the haze rode on the composite (`fs_both`), not on a pass of its own.
        assert_eq!(
            (s.ao_passes, s.haze_passes),
            (sf_render::ao::PASSES, 0),
            "{setup:?}"
        );
    }
    set_round(&mut r, &map, vp, Round::Nothing);
    let empty_on = render_checked(&mut r);
    // A shadow left behind would leave its island in this picture and in the first one alike, and no pixel
    // below would show it.
    let s = r.draw_stats();
    assert_eq!(
        (s.shadow_instances, s.haze_island_instances),
        (0, 0),
        "{setup:?}: the empty scene still draws a shadow or an island"
    );
    r.set_haze(None).unwrap();
    let empty_off = render_checked(&mut r);
    assert_eq!(r.draw_stats().shadow_instances, 0, "{setup:?}");
    set_round(&mut r, &map, vp, Round::Unit);
    let off = render_checked(&mut r);
    // The bookend, compared at the end of the test, after the checks of what the pictures show.
    r.set_haze(Some(look())).unwrap();
    let again = render_checked(&mut r);
    drop(r);
    let points: Vec<Option<Vec3>> = (0..SIZE * SIZE)
        .map(|i| terrain_point(&map, vp, i % SIZE, i / SIZE))
        .collect();
    // The island lies on the plane of the contact shadow's corners, not on every bump of the terrain under it, so
    // a pixel is put in the flat part or past the outer edge with a margin of 25 % of its distance.
    let inside = island_at(&map, vp, &points, 1.25);
    let outside = island_at(&map, vp, &points, 0.75);
    let (mut unit, mut flat, mut beyond, mut hazed) = (0, 0, 0, 0);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let i = (y * SIZE + x) as usize;
            let is_unit = off.pixel(x, y) != empty_off.pixel(x, y);
            if is_unit {
                // Every pixel of the unit (its body, and the contact shadow under it) is the haze-off picture.
                assert_eq!(on.pixel(x, y), off.pixel(x, y), "unit ({x}, {y})");
                unit += 1;
            } else if inside[i] == Some(1.0) {
                // The ground inside the flat part: the haze-off picture.
                assert_eq!(on.pixel(x, y), off.pixel(x, y), "flat ({x}, {y})");
                flat += 1;
            } else if outside[i] == Some(0.0) {
                // Outside the island: no clear halo, the hazed picture without the unit.
                assert_eq!(on.pixel(x, y), empty_on.pixel(x, y), "beyond ({x}, {y})");
                beyond += 1;
                if on.pixel(x, y) != off.pixel(x, y) {
                    hazed += 1;
                }
            }
        }
    }
    println!("{setup:?}: {unit} unit, {flat} flat, {beyond} beyond pixels, {hazed} of them hazed");
    if !setup.ao && !setup.live_msaa && !setup.resized {
        save(&format!("haze_island_msaa{msaa}_on.png"), &on);
        save(&format!("haze_island_msaa{msaa}_off.png"), &off);
    }
    assert!(
        unit > 300 && flat > 300 && beyond > 10_000,
        "{unit} {flat} {beyond}"
    );
    assert!(
        hazed * 2 > beyond,
        "the ground past the island is hazed: {hazed}"
    );
    assert!(
        again.pixels == on.pixels,
        "{setup:?}: the first picture drawn again differs, a state leaked between the pictures"
    );
}

/// The unit and the ground inside the island's flat part are the haze-off picture bit for bit; outside the outer
/// edge the picture is the hazed one without the unit bit for bit (no clear halo larger than the island), and hazed.
#[test]
fn the_island_keeps_a_unit_and_its_ground_clear_bit_for_bit() {
    island_exact(1);
}

/// The same under MSAA 4: the mask's resolve leaves no hazy fringe on the unit's edges and no clear halo.
#[test]
fn the_island_keeps_a_unit_and_its_ground_clear_bit_for_bit_under_msaa_4() {
    island_exact(4);
}

/// A cutout card (alpha mode `MASK`, one leaf-green texture, opaque but for its outer corners), loaded like a
/// tree's GLB and drawn through the cutout pipeline at `at`, 3 x 3 m, turned to face the camera of `vp`.
fn put_tree(r: &mut Renderer, vp: Mat4, at: Vec3) {
    use sf_render::glb::writer::{self, Image, Node, Prim, Scene};
    use sf_render::model::{BUILTIN_MESHES, MeshId};
    let mut rgba = Vec::new();
    for y in 0..32_i32 {
        for x in 0..32_i32 {
            let corner = (x - 16).abs() + (y - 16).abs() > 28;
            rgba.extend_from_slice(&[40, 150, 40, if corner { 0 } else { 255 }]);
        }
    }
    let corners = [(-1.0, 0.0), (1.0, 0.0), (1.0, 2.0), (-1.0, 2.0)];
    let prim = Prim {
        positions: corners.iter().map(|&(s, t)| [s, t, 0.0]).collect(),
        normals: vec![[0.0, 0.0, 1.0]; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        material: 0,
        uvs: Some(
            corners
                .iter()
                .map(|&(s, t)| [(s + 1.0) / 2.0, 1.0 - t / 2.0])
                .collect(),
        ),
        ..Prim::default()
    };
    let node = |name: &str, children: Vec<usize>, prim: Option<Prim>| Node {
        name: name.into(),
        children,
        prim,
        ..Node::default()
    };
    let scene = Scene {
        materials: vec![("leaves".into(), [1.0; 3])],
        nodes: vec![
            node("tree_LOD0", vec![1], None),
            node("leaf_LOD0", vec![2], None),
            node("leaf_mesh_LOD0", vec![], Some(prim)),
        ],
        roots: vec![0],
        version: "2.0".into(),
        images: vec![Image::Embedded {
            bytes: sf_render::texture::encode_png(32, 32, &rgba),
            mime: "image/png".into(),
        }],
        base_textures: vec![(0, 0)],
        masks: vec![(0, Some(0.5))],
        ..Scene::default()
    };
    let model = sf_render::glb::load_glb(
        &writer::write(&scene),
        &sf_render::glb::AxisConvention::ENGINE,
    )
    .expect("the card loads");
    assert!(model.levels[0].parts[0].mesh.is_cutout());
    let set = sf_render::glb::model_set(
        std::slice::from_ref(&model),
        &sf_render::glb::DEFAULT_SWITCH_PX,
    )
    .expect("one model");
    r.set_model_meshes(set.extra_meshes());
    let eye = sf_render::surface::eye_from_view_proj(vp);
    let yaw = (eye.x - at.x).atan2(eye.z - at.z);
    let m = Mat4::from_translation(at)
        * Mat4::from_rotation_y(yaw)
        * Mat4::from_scale(Vec3::splat(1.5));
    r.set_mesh_instances(
        MeshId(BUILTIN_MESHES as u16),
        &[sf_render::scene::Instance {
            model: m.to_cols_array_2d(),
            color: [1.0; 4],
        }],
    );
}

/// WP11.11t step 6 (sweep-259 defect 4): a cutout tree over a unit's island writes the static 0 into the mask, so
/// it is hazed like a structure, with one sample (`fs_cutout`) and with four (`fs_cutout_a2c`). The tree's pixels
/// are those that differ, with the haze off, from the picture of the unit alone.
#[test]
fn a_tree_over_an_island_is_hazed() {
    for msaa in [1, 4] {
        // One renderer per sample count draws the four pictures, the first one again at the end.
        let (mut r, vp, map) = island_scene(msaa, None, Round::Unit);
        let unit_off = render_checked(&mut r);
        set_round(&mut r, &map, vp, Round::UnitAndTree);
        let tree_off = render_checked(&mut r);
        r.set_haze(Some(look())).unwrap();
        let tree_on = render_checked(&mut r);
        let cutout_calls = r.draw_stats().cutout_draw_calls;
        r.set_haze(None).unwrap();
        set_round(&mut r, &map, vp, Round::Unit);
        assert!(
            render_checked(&mut r).pixels == unit_off.pixels,
            "MSAA {msaa}: the first picture drawn again differs, a state leaked between the pictures"
        );
        drop(r);
        assert_eq!(cutout_calls, 1, "the card is drawn as a cutout");
        let (mut tree, mut hazed) = (0, 0);
        for y in 0..SIZE {
            for x in 0..SIZE {
                if tree_off.pixel(x, y) != unit_off.pixel(x, y) {
                    tree += 1;
                    if tree_on.pixel(x, y) != tree_off.pixel(x, y) {
                        hazed += 1;
                    }
                }
            }
        }
        println!("MSAA {msaa}: {hazed} of {tree} tree pixels hazed");
        assert!(tree > 300, "MSAA {msaa}: only {tree} tree pixels");
        assert!(
            hazed as f32 > 0.95 * tree as f32,
            "MSAA {msaa}: the tree keeps the island's clear: {hazed} of {tree} hazed"
        );
    }
}

/// WP11.11t step 6: the island holds with the occlusion on (the haze rides on the composite's `fs_both`), with
/// one sample and with four.
#[test]
fn the_island_holds_under_the_occlusion() {
    for msaa in [1, 4] {
        island_exact_with(Setup {
            ao: true,
            ..Setup::plain(msaa)
        });
    }
}

/// WP11.11t step 6: the island holds after `set_msaa(4)` and after `resize` on a renderer that had drawn a picture
/// already, with and without the occlusion (a pass that kept a view of the old mask would read a dead texture or
/// the wrong size).
#[test]
fn the_island_holds_after_set_msaa_and_resize_on_a_live_renderer() {
    for ao in [false, true] {
        island_exact_with(Setup {
            ao,
            live_msaa: true,
            ..Setup::plain(4)
        });
        island_exact_with(Setup {
            ao,
            resized: true,
            ..Setup::plain(1)
        });
    }
}

/// A static mesh (a structure) on an island is hazed: it writes 0 into the mask; the ground round it stays clear.
#[test]
fn a_structure_on_an_island_is_hazed_and_a_unit_is_not() {
    // One renderer draws the three pictures, the first one again at the end.
    let (mut r, vp, map) = island_scene(1, None, Round::StaticBox);
    let off = render_checked(&mut r);
    set_round(&mut r, &map, vp, Round::Nothing);
    let empty_off = render_checked(&mut r);
    set_round(&mut r, &map, vp, Round::StaticBox);
    r.set_haze(Some(look())).unwrap();
    let on = render_checked(&mut r);
    r.set_haze(None).unwrap();
    assert!(
        render_checked(&mut r).pixels == off.pixels,
        "the first picture drawn again differs, a state leaked between the pictures"
    );
    drop(r);
    let (mut body, mut hazed) = (0, 0);
    for y in 0..SIZE {
        for x in 0..SIZE {
            // The box's own pixels (the contact shadow is the same in both pictures).
            let with_shadow_only = off.pixel(x, y) != empty_off.pixel(x, y);
            if with_shadow_only {
                body += 1;
                if on.pixel(x, y) != off.pixel(x, y) {
                    hazed += 1;
                }
            }
        }
    }
    println!("{hazed} of {body} pixels of the box and its shadow are hazed");
    // The shadow lies inside the flat part (clear), the box's faces are hazed: most of the pixels.
    assert!(body > 300 && hazed * 2 > body, "{hazed} of {body}");
}

/// A renderer with the island scene's map, camera and light, and no object: the setup of [`draw_instanced`].
fn instanced_renderer(map: &Map) -> Renderer {
    let (vp, dist) = map_view(map);
    let mut r = renderer_of_msaa(SIZE, SIZE, 1);
    r.set_terrain(map);
    r.set_view_proj(vp);
    r.set_focus_distance(Some(dist * 0.5));
    r.set_haze_light(colours());
    r.set_scene(&[]);
    r
}

/// One picture of `objects` on a renderer of [`instanced_renderer`], which may have drawn other objects before: the
/// objects and the haze are set anew. An object is `(kind, dx)`: `"unit"`, the same model marked as a `"structure"`,
/// or as an object without a contact shadow (`"shadowless"`, an ore field's class), standing `dx` metres east of the
/// test unit's spot, in this order in the instancer's input (ids 1, 2, ...).
fn draw_instanced(
    r: &mut Renderer,
    map: &Map,
    haze: Option<HazeLook>,
    objects: &[(&str, f32)],
) -> Rgba8 {
    use sf_math::render_bridge::metres_to_cells;
    use sf_render::{Frustum, Instancer, Motion, Style, UnitId};
    let (vp, _) = map_view(map);
    let at = unit_spot(map, vp);
    let mut inst = Instancer::new(Style::embedded(), (map.width() as f32, map.height() as f32));
    let motions: Vec<Motion> = objects
        .iter()
        .enumerate()
        .map(|(n, &(o, dx))| {
            let p = sf_math::Vec2::new(metres_to_cells(at.x + dx), metres_to_cells(at.z));
            let m =
                Motion::from_fixed(0, 0, p, p, sf_math::Facing::new(0), sf_math::Facing::new(0))
                    .with_id(UnitId::from_parts(n as u32 + 1, 0));
            match o {
                "structure" => m.with_structure(true),
                "shadowless" => m.with_shadow_class(sf_render::shadow::ShadowClass::None),
                _ => m,
            }
        })
        .collect();
    inst.update_tick(motions);
    inst.build(&Frustum::from_view_proj(vp), 0.0, |x, z| {
        map.height_at(x, z)
    });
    r.upload_units(&inst);
    r.set_haze(haze).unwrap();
    render_checked(r)
}

/// WP0.109 (final review A2): the split draw. A unit and a structure of the same model in one frame share one mesh
/// list; `put_hazed_first` puts the structure at its head and `draw_hazed_first` draws the head with the hazed
/// blend constant and the tail with the unit's. The unit comes first in the instancer's input, so the list is
/// reordered. Through the game's path the structure's pixels are hazed and the unit's are bit for bit those of
/// the frame without the haze. Mutation: the head drawn with the unit's constant (or the tail with the hazed one)
/// fails one of the two asserts. An object's pixels are those that change when it is taken out of the frame of both.
/// One renderer draws the four frames: its setup is most of the run time.
#[test]
fn a_unit_and_a_structure_of_one_mesh_in_one_frame_are_split_by_the_haze() {
    const APART: f32 = 3.0;
    let both = [("unit", 0.0), ("structure", APART)];
    let map = test_map();
    let mut r = instanced_renderer(&map);
    let mut shot = |haze, objects: &[(&str, f32)]| draw_instanced(&mut r, &map, haze, objects);
    let unit_only = shot(None, &both[..1]);
    let structure_only = shot(None, &both[1..]);
    let off = shot(None, &both);
    let on = shot(Some(look()), &both);
    let (mut unit, mut unit_hazed, mut building, mut building_hazed) = (0, 0, 0, 0);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let is_unit = off.pixel(x, y) != structure_only.pixel(x, y);
            let is_building = off.pixel(x, y) != unit_only.pixel(x, y);
            let changed = on.pixel(x, y) != off.pixel(x, y);
            match (is_unit, is_building) {
                (true, false) => {
                    unit += 1;
                    unit_hazed += usize::from(changed);
                }
                (false, true) => {
                    building += 1;
                    building_hazed += usize::from(changed);
                }
                _ => {}
            }
        }
    }
    println!("unit: {unit_hazed} of {unit} hazed; structure: {building_hazed} of {building} hazed");
    assert!(
        unit > 100 && building > 100,
        "{unit} unit, {building} structure pixels"
    );
    assert_eq!(
        unit_hazed, 0,
        "the unit sharing the structure's mesh is hazed"
    );
    assert!(
        building_hazed * 2 > building,
        "the structure sharing the unit's mesh is not hazed: {building_hazed} of {building}"
    );
}

/// WP11.11t (owner decision of 18-12-2026, buildings are hazed): through the game's own path (`Instancer`,
/// `upload_units`) a structure and an object without a contact shadow are drawn hazed, a unit of the same model on
/// the same spot is not (it keeps the clear of its island). The pixels of the object and its contact shadow are
/// those that differ from the picture without it. (`a_structure_on_an_island_is_hazed_and_a_unit_is_not` is the
/// `set_scene` path of the static meshes.)
#[test]
fn a_structure_is_hazed_through_the_instancer_and_a_unit_is_not() {
    // One renderer draws every picture (its setup is most of the run time), the empty one again at the end.
    let map = test_map();
    let mut r = instanced_renderer(&map);
    let mut shot = |haze, object: Option<&str>| {
        let objects: Vec<(&str, f32)> = object.map(|o| (o, 0.0)).into_iter().collect();
        draw_instanced(&mut r, &map, haze, &objects)
    };
    let empty = shot(None, None);
    let mut shares = Vec::new();
    for object in ["unit", "structure", "shadowless"] {
        let off = shot(None, Some(object));
        let on = shot(Some(look()), Some(object));
        let (mut body, mut hazed) = (0, 0);
        for y in 0..SIZE {
            for x in 0..SIZE {
                if off.pixel(x, y) != empty.pixel(x, y) {
                    body += 1;
                    if on.pixel(x, y) != off.pixel(x, y) {
                        hazed += 1;
                    }
                }
            }
        }
        println!("{object}: {hazed} of {body} pixels hazed");
        assert!(body > 100, "{object}: only {body} pixels drawn");
        shares.push(hazed as f32 / body as f32);
    }
    assert!(
        shot(None, None).pixels == empty.pixels,
        "the first picture drawn again differs, a state leaked between the pictures"
    );
    assert_eq!(shares[0], 0.0, "the unit is hazed");
    assert!(
        shares[1] > 0.5,
        "the structure is not hazed: {:.3}",
        shares[1]
    );
    assert!(
        shares[2] > 0.9,
        "the shadowless object is not hazed: {:.3}",
        shares[2]
    );
}

/// The islands are one instanced draw call while the haze is on (none while it is off), one instance per contact
/// shadow; the haze-only and composite states are unchanged.
#[test]
fn the_islands_are_one_draw_call_while_the_haze_is_on() {
    let (mut r, _, map) = island_scene(1, Some(look()), Round::Unit);
    let at = unit_spot(&map, map_view(&map).0);
    let many: Vec<_> = (0..50)
        .map(|i| unit_shadow(&map, at + Vec3::new(i as f32 * 0.3, 0.0, 0.0)))
        .collect();
    r.set_shadows(&many);
    render_checked(&mut r);
    let s = r.draw_stats();
    assert_eq!((s.haze_island_draw_calls, s.haze_island_instances), (1, 50));
    assert_eq!(s.shadow_draw_calls, 1);
    r.set_haze(None).unwrap();
    render_checked(&mut r);
    let s = r.draw_stats();
    assert_eq!((s.haze_island_draw_calls, s.haze_island_instances), (0, 0));
}

/// WP11.18b: on no screen of the game does the shipped look haze anything: at the zooms 0, 0.12, 0.30 and 0.50, at
/// 16:9, 21:9 and 32:9, on level ground, the picture with the haze on is the one without it bit for bit, and nothing
/// of it is recorded: no haze pass, no clear island (the mask is resolved under the same condition).
#[test]
fn no_screen_of_the_game_is_hazed_by_the_shipped_look() {
    let cfg = sf_render::zoom::CameraSettings::embedded()
        .camera_config(sf_render::camera::DVec2::new(512.0, 512.0));
    let map = flat_test_map();
    let unit = unit_shadow(&map, Vec3::new(256.0, 0.0, 256.0));
    for (w, h) in [(320, 180), (640, 270), (640, 180)] {
        let mut cam = sf_render::Camera::new(cfg, w, h);
        cam.set_focus(sf_render::camera::DVec2::new(256.0, 256.0));
        let mut r = renderer_of_msaa(w, h, 4);
        r.set_scene(&[ground()]);
        r.set_shadows(&[unit]);
        r.set_haze_light(colours());
        let mut frame = |zoom: f64, haze: Option<HazeLook>| {
            cam.set_zoom(zoom);
            r.set_view_proj(cam.view_proj());
            r.set_focus_distance(Some(cam.distance() as f32));
            r.set_haze(haze).unwrap();
            let img = render_checked(&mut r);
            let s = r.draw_stats();
            (img, (s.haze_passes, s.haze_island_draw_calls))
        };
        for zoom in [0.0, 0.12, 0.30, 0.50] {
            let (off, _) = frame(zoom, None);
            let (on, recorded) = frame(zoom, Some(HazeLook::embedded()));
            assert_eq!(recorded, (0, 0), "{w} x {h}, zoom {zoom}: passes, islands");
            let n = differing(&off, &on);
            assert_eq!(n, 0, "{w} x {h}, zoom {zoom}: {n} pixels hazed");
        }
        // The same scene with a haze that reaches the screen: a pass and the island.
        assert_eq!(frame(0.0, Some(look())).1, (1, 1), "{w} x {h}");
    }
}

/// The test map with the height (metres, up to 10) that `height` gives each vertex.
fn map_with(height: impl Fn(u32, u32) -> f32) -> Map {
    let map = test_map();
    let heights = (0..=map.height())
        .flat_map(|z| (0..=map.width()).map(move |x| (x, z)))
        .map(|(x, z)| (height(x, z) / 10.0 * 65535.0).round() as u16)
        .collect();
    Map::from_parts(
        map.width(),
        map.height(),
        10.0,
        map.materials().to_vec(),
        heights,
        map.cells().to_vec(),
    )
    .expect("the test map with other heights")
}

/// WP11.18b: the frame skip measures to the map's own lowest ground. The camera stands over ground at 8 m; on the
/// plane at 8 m its top corners are 1.9 focus distances away, on the plane at 0 they are 3.5, past the start of the
/// shipped haze. Level ground at 8 m: skipped. A valley at 0 up the screen: hazed, and seen. One low vertex: hazed too.
#[test]
fn the_frame_skip_measures_to_the_lowest_ground_of_the_map() {
    let vp = view(Vec3::new(32.0, 8.0, 40.0), 14.0, 46.0);
    let mut r = renderer_of(SIZE, SIZE);
    r.set_scene(&[]);
    r.set_view_proj(vp);
    r.set_focus_distance(Some(14.0));
    // A colour that shows at a few hundredths of haze.
    r.set_haze_light(HazeColours {
        colour: [1.0; 3],
        sun_tint: [1.0; 3],
    });
    let mut frames = |map: &Map| {
        r.set_terrain(map);
        r.set_haze(None).unwrap();
        let off = render_checked(&mut r);
        r.set_haze(Some(HazeLook::embedded())).unwrap();
        let on = render_checked(&mut r);
        (r.draw_stats().haze_passes, differing(&off, &on))
    };
    assert_eq!(frames(&map_with(|_, _| 8.0)), (0, 0), "level ground at 8 m");
    // The top of the screen looks over the edge at z 28 (the level ground there would be met at z 26.5).
    let (passes, hazed) = frames(&map_with(|_, z| if z < 28 { 0.0 } else { 8.0 }));
    assert_eq!(passes, 1, "a valley at 0");
    assert!(hazed > 100, "{hazed} pixels of the valley are hazed");
    // An odd vertex, which `ground_range` does not read.
    let pit = map_with(|x, z| if (x, z) == (33, 41) { 0.0 } else { 8.0 });
    assert_eq!(frames(&pit).0, 1, "one vertex at 0");
}

/// WP11.19c: only ground in view counts. A valley at 0 beside the picture, in a chunk (32 m) the camera does not see, leaves the frame
/// without haze, and the picture is that without it; with the valley in the chunk in view the haze is on.
#[test]
fn the_frame_skip_does_not_measure_to_ground_out_of_view() {
    let vp = view(Vec3::new(54.0, 8.0, 50.0), 14.0, 46.0);
    let mut r = renderer_of(SIZE, SIZE);
    r.set_scene(&[]);
    r.set_view_proj(vp);
    r.set_focus_distance(Some(14.0));
    let mut frames = |map: &Map| {
        r.set_terrain(map);
        r.set_haze(None).unwrap();
        let off = render_checked(&mut r);
        r.set_haze(Some(HazeLook::embedded())).unwrap();
        let on = render_checked(&mut r);
        (r.draw_stats().haze_passes, differing(&off, &on))
    };
    let valley_to = |end: u32| map_with(move |x, z| if x < end && z > 40 { 0.0 } else { 8.0 });
    assert_eq!(frames(&valley_to(24)), (0, 0), "a valley out of view");
    assert_eq!(frames(&valley_to(34)).0, 1, "a valley in the chunk in view");
}

// ---------------------------------------------------------------------------------------------
// WP11.11p: the dust behind moving vehicles (docs/rules/dust.md). A cloud of the shipped dust (`dust_cloud`, made by
// the game's own particle pool from `effects.ron`) is drawn with `Renderer::set_ground_effects`: flat discs in the
// scene pass after the contact shadows and before the models.

/// The dust cloud the tests draw at `at`: 40 discs, 10 m across, at most 64 px on this 256 px picture.
fn dust_at(at: Vec3, vp: Mat4) -> Vec<sf_render::EffectInstance> {
    let fov_y = sf_render::CameraConfig::default().fov_y as f32;
    super::dust_cloud::cloud(at, 40, 10.0, 64.0, vp, [SIZE as f32; 2], fov_y)
}

/// The pixel a world point is drawn at.
fn pixel_at(vp: Mat4, p: Vec3) -> (u32, u32) {
    let c = vp * p.extend(1.0);
    (
        ((c.x / c.w * 0.5 + 0.5) * SIZE as f32) as u32,
        ((0.5 - c.y / c.w * 0.5) * SIZE as f32) as u32,
    )
}

/// The worst channel difference, of 255, between the hazed picture `on` at the dust cloud's middle `(px, py)` and
/// the unhazed picture `off` there blended with the haze of the ground behind that pixel (a disc writes no depth,
/// so the composite hazes its pixel with the haze of the ground it lies on). `bare` is `off` without the dust.
fn dust_haze_error(
    map: &Map,
    vp: Mat4,
    dist: f32,
    (px, py): (u32, u32),
    [bare, off, on]: [&Rgba8; 3],
) -> f32 {
    let l = look();
    assert!((10..SIZE - 10).contains(&py), "the cloud is in the picture");
    // The cloud is seen: the pixel is mostly dust, not ground.
    let seen = (0..3)
        .map(|ch| (i32::from(off.pixel(px, py)[ch]) - i32::from(bare.pixel(px, py)[ch])).abs())
        .max()
        .unwrap();
    assert!(seen >= 40, "the dust cloud covers its ground: {seen}/255");
    let eye = sf_render::surface::eye_from_view_proj(vp);
    let ground = terrain_point(map, vp, px, py).expect("ground behind the cloud");
    let h = haze::amount(&l, (ground - eye).length(), dist, ground.y);
    assert!(h > 0.1, "the cloud stands in haze: {h}");
    let view_h = (Vec2::new(ground.x, ground.z) - Vec2::new(eye.x, eye.z)).normalize_or_zero();
    let hc = haze::colour(&l, &colours(), view_h, sun_h(), h);
    let unhazed = rgb_lin(off, px, py);
    let expect = haze::blend(unhazed, hc, h);
    // The haze moves this pixel by more than the tolerance, so a cloud left out of the haze fails.
    let moved = (0..3)
        .map(|ch| (srgb(expect[ch]) - srgb(unhazed[ch])).abs())
        .fold(0.0, f32::max);
    assert!(moved >= 6.0, "the haze is seen on the cloud: {moved}/255");
    let got = on.pixel(px, py);
    [expect.x, expect.y, expect.z]
        .into_iter()
        .enumerate()
        .map(|(ch, e)| (srgb(e) - f32::from(got[ch])).abs())
        .fold(0.0, f32::max)
}

/// Dust far away takes the haze of the ground it lies on (as smoke takes the haze of its own place).
#[test]
fn a_cloud_of_the_shipped_dust_is_hazed_like_the_ground_it_lies_on() {
    let map = test_map();
    let (vp, eye_dist) = map_view(&map);
    let dist = eye_dist * 0.2;
    let at = terrain_point(&map, vp, 128, 60).expect("on the map") + Vec3::new(0.0, 0.3, 0.0);
    let cloud = dust_at(at, vp);
    // One renderer draws the pictures (its setup is most of the run time), the first one again at the end.
    let mut r = renderer_of(SIZE, SIZE);
    r.set_terrain(&map);
    r.set_view_proj(vp);
    r.set_focus_distance(Some(dist));
    r.set_haze_light(colours());
    let mut shot = |haze: Option<HazeLook>, dust: bool| {
        r.set_haze(haze).unwrap();
        r.set_ground_effects(if dust { &cloud } else { &[] });
        render_checked(&mut r)
    };
    let (bare, off, on) = (
        shot(None, false),
        shot(None, true),
        shot(Some(look()), true),
    );
    assert!(
        shot(None, false).pixels == bare.pixels,
        "the first picture drawn again differs, a state leaked between the pictures"
    );
    let worst = dust_haze_error(&map, vp, dist, pixel_at(vp, at), [&bare, &off, &on]);
    println!("dust cloud: worst channel difference {worst:.2}/255");
    assert!(worst <= 2.0, "{worst}/255");
    save("haze_dust_off.png", &off);
    save("haze_dust_on.png", &on);
}

/// Dust does not write the haze mask. In a frame whose mask is in use (a unit with its clear island is drawn), a
/// dust cloud beside the unit, outside its island, is hazed in full: a dust that wrote the mask, as the unit does,
/// would stand clear of the haze like the unit.
#[test]
fn the_shipped_dust_does_not_write_the_haze_mask() {
    // One renderer draws the pictures (its setup is most of the run time), the first one again at the end.
    let (mut r, vp, map) = island_scene(1, None, Round::Unit);
    let bare = render_checked(&mut r);
    let dist = map_view(&map).1 * 0.5;
    let unit = unit_spot(&map, vp);
    // On the ground below the unit in the picture, the first place past the island's outer edge (checked below).
    let half = unit_shadow(&map, unit).shape;
    let at = (60..240)
        .step_by(4)
        .filter_map(|y| terrain_point(&map, vp, 128, y))
        .find(|p| {
            sf_render::haze_mask::island_value(
                &look(),
                [half[0], half[1]],
                [p.x - unit.x, p.z - unit.z],
            ) == 0.0
        })
        .expect("a place outside the island is in the picture")
        + Vec3::new(0.0, 0.3, 0.0);
    assert_eq!(
        sf_render::haze_mask::island_value(
            &look(),
            [half[0], half[1]],
            [at.x - unit.x, at.z - unit.z]
        ),
        0.0,
        "the cloud is outside the unit's island: {} m, {} m from it",
        at.x - unit.x,
        at.z - unit.z
    );
    let cloud = dust_at(at, vp);
    r.set_ground_effects(&cloud);
    let off = render_checked(&mut r);
    r.set_haze(Some(look())).unwrap();
    let on = render_checked(&mut r);
    r.set_haze(None).unwrap();
    r.set_ground_effects(&[]);
    assert!(
        render_checked(&mut r).pixels == bare.pixels,
        "the first picture drawn again differs, a state leaked between the pictures"
    );
    drop(r);
    let worst = dust_haze_error(&map, vp, dist, pixel_at(vp, at), [&bare, &off, &on]);
    println!("dust beside a unit: worst channel difference {worst:.2}/255");
    assert!(worst <= 2.0, "{worst}/255");
}

/// A unit is never under the dust: the discs are drawn before the models, so with a thick cloud right in front of
/// a unit (between it and the camera) every pixel of the unit is the picture without dust bit for bit, while the
/// ground round it is dusty. No contact shadow here, so that "a pixel of the unit" is "a pixel the unit changes".
#[test]
fn a_unit_is_never_under_the_dust() {
    let map = test_map();
    let (vp, _) = map_view(&map);
    let spot = terrain_point(&map, vp, 128, 128).expect("the middle of the screen is on the map");
    let model = Mat4::from_translation(Vec3::new(spot.x, map.height_at(spot.x, spot.z), spot.z))
        * Mat4::from_scale(Vec3::new(2.0, 1.2, 1.4));
    let eye = sf_render::surface::eye_from_view_proj(vp);
    // The cloud's middle: 1.5 m from the unit's middle towards the camera, 0.6 m up (in front of its near face).
    let towards = (eye - spot).normalize();
    let at = spot + Vec3::new(0.0, 0.6, 0.0) + towards * 1.5;
    let fov_y = sf_render::CameraConfig::default().fov_y as f32;
    let cloud = super::dust_cloud::cloud(at, 40, 6.0, 200.0, vp, [SIZE as f32; 2], fov_y);
    // One renderer draws the four pictures (its setup is most of the run time), the first one again at the end.
    let mut r = renderer_of(SIZE, SIZE);
    r.set_terrain(&map);
    r.set_view_proj(vp);
    r.set_scene(&[]);
    let one = [sf_render::scene::Instance {
        model: model.to_cols_array_2d(),
        color: [0.60, 0.10, 0.08, 1.0],
    }];
    let mut shot = |unit: bool, dust: bool| {
        r.set_instances(MeshKind::Cube, if unit { &one } else { &[] });
        r.set_ground_effects(if dust { &cloud } else { &[] });
        render_checked(&mut r)
    };
    let (empty, unit, dusty_unit, dusty) = (
        shot(false, false),
        shot(true, false),
        shot(true, true),
        shot(false, true),
    );
    assert!(
        shot(false, false).pixels == empty.pixels,
        "the first picture drawn again differs, a state leaked between the pictures"
    );
    let pixels = |img: &Rgba8| -> Vec<[u8; 4]> {
        img.pixels
            .chunks_exact(4)
            .map(|p| [p[0], p[1], p[2], p[3]])
            .collect()
    };
    let (e, u, du, d) = (
        pixels(&empty),
        pixels(&unit),
        pixels(&dusty_unit),
        pixels(&dusty),
    );
    let (mut of_unit, mut covered, mut dusty_ground) = (0, 0, 0);
    for i in 0..e.len() {
        if u[i] != e[i] {
            of_unit += 1;
            assert_eq!(du[i], u[i], "pixel {i} of the unit is under dust");
            // Where the dust alone changes the ground here, drawn last it would have changed the unit too.
            covered += usize::from(d[i] != e[i]);
        } else if du[i] != u[i] {
            dusty_ground += 1;
        }
    }
    println!(
        "unit {of_unit} px, {covered} of them inside the cloud, dusty ground {dusty_ground} px"
    );
    assert!(of_unit >= 150, "the unit is in the picture: {of_unit}");
    assert!(
        covered * 2 >= of_unit,
        "the cloud lies over the unit's place: {covered} of {of_unit}"
    );
    assert!(
        dusty_ground >= 300,
        "the ground round the unit is dusty: {dusty_ground}"
    );
    save("dust_unit_clear.png", &dusty_unit);
}

/// The test map with every height 0: level ground.
fn flat_test_map() -> Map {
    let map = test_map();
    let flat = Map::from_parts(
        map.width(),
        map.height(),
        map.height_scale(),
        map.materials().to_vec(),
        vec![0; map.heights().len()],
        map.cells().to_vec(),
    )
    .expect("flat copy");
    match map.terrain() {
        Some(t) => flat
            .with_terrain(t.clone(), &sf_data::terrain::TerrainTypes::embedded())
            .expect("terrain on the flat copy"),
        None => flat,
    }
}

/// A disc of dust is a disc lying on the ground (WP11.11p fix round): one disc of the shipped dust on level ground,
/// `lift_m` above it as the game puts it, seen at the game's pitch (zoom 0.12). Drawn, it is the ground's ellipse:
/// its top and bottom rows are where the disc's far and near edge project (within 2 px, at the radius its drawn
/// width shows), and it is as high on the screen as it is wide times the sine of the angle the camera looks down
/// at it (within 10 %). A screen-facing quad with the depth of its middle fails both: the half of it that lies
/// over nearer ground is behind that ground (measured on the old draw: 1268 px above the middle row, 234 below).
/// The near half is larger than the far half on the screen (perspective), so the test does not ask for as many
/// pixels above the middle as below it.
#[test]
fn a_dust_disc_is_whole_and_lies_on_the_ground() {
    let map = flat_test_map();
    let cfg = sf_render::CameraConfig {
        map_size: sf_render::camera::DVec2::new(f64::from(map.width()), f64::from(map.height())),
        ..sf_render::CameraConfig::default()
    };
    let mut c = sf_render::Camera::new(cfg, SIZE, SIZE);
    c.set_zoom(0.12);
    c.set_focus(sf_render::camera::DVec2::new(32.0, 32.0));
    let vp = c.view_proj();
    let lift = sf_data::effects::Effects::embedded().dust.lift_m;
    let ground = terrain_point(&map, vp, SIZE / 2, SIZE / 2).expect("the middle is on the map");
    let at = ground + Vec3::new(0.0, lift, 0.0);
    let fov_y = sf_render::CameraConfig::default().fov_y as f32;
    let disc = super::dust_cloud::cloud(at, 1, 4.0, 400.0, vp, [SIZE as f32; 2], fov_y);
    let shot = |dust: bool| {
        let mut r = renderer_of(SIZE, SIZE);
        r.set_terrain(&map);
        r.set_view_proj(vp);
        if dust {
            r.set_ground_effects(&disc);
        }
        render_checked(&mut r)
    };
    let (bare, dusty) = (shot(false), shot(true));
    let (cx, cy) = pixel_at(vp, at);
    let (mut above, mut below) = (0u32, 0u32);
    let (mut x0, mut x1, mut y0, mut y1) = (u32::MAX, 0, u32::MAX, 0);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (a, b) = (bare.pixel(x, y), dusty.pixel(x, y));
            let d = (0..3)
                .map(|ch| (i32::from(a[ch]) - i32::from(b[ch])).abs())
                .max()
                .unwrap();
            if d < 4 {
                continue;
            }
            match y.cmp(&cy) {
                std::cmp::Ordering::Less => above += 1,
                std::cmp::Ordering::Greater => below += 1,
                std::cmp::Ordering::Equal => {}
            }
            (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
        }
    }
    assert!(
        above + below >= 200,
        "the disc is drawn: {above} + {below} px"
    );
    let eye = sf_render::surface::eye_from_view_proj(vp);
    let sin_pitch = (eye.y - at.y) / (eye - at).length();
    let (wide, high) = ((x1 - x0 + 1) as f32, (y1 - y0 + 1) as f32);
    // Where the disc's edge projects, at the radius its drawn width shows (the soft edge is cut at the same share
    // of the radius in every direction).
    let toward = Vec3::new(eye.x - at.x, 0.0, eye.z - at.z).normalize();
    let right = Vec3::new(-toward.z, 0.0, toward.x);
    let row = |p: Vec3| {
        let c = vp * p.extend(1.0);
        (0.5 - c.y / c.w * 0.5) * SIZE as f32
    };
    let col = |p: Vec3| {
        let c = vp * p.extend(1.0);
        (c.x / c.w * 0.5 + 0.5) * SIZE as f32
    };
    let full = 2.0; // the test's disc, 4 m across
    let k = wide / (col(at + right * full) - col(at - right * full)).abs();
    let (top, bottom) = (row(at - toward * full * k), row(at + toward * full * k));
    println!(
        "dust disc at ({cx}, {cy}): {above} px above, {below} below; {wide} x {high} px, height / width {:.3} \
         against sin(pitch) {sin_pitch:.3}; rows {y0}..={y1} against the projected edge {top:.1}..{bottom:.1}",
        high / wide
    );
    save("dust_disc_on_the_ground.png", &dusty);
    assert!(
        (y0 as f32 - top).abs() <= 2.0 && (y1 as f32 - bottom).abs() <= 2.0,
        "the disc is whole: rows {y0}..={y1} against {top:.1}..{bottom:.1}"
    );
    assert!(
        (high / wide / sin_pitch - 1.0).abs() <= 0.10,
        "the disc lies on the ground: {high} / {wide} against {sin_pitch}"
    );
}
