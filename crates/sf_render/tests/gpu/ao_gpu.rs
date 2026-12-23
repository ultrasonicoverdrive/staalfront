//! WP11.11i: the screen-space ambient occlusion on the GPU, on ground planes, slabs, boxes and a tower.
//!
//! The occlusion is read from its own debug view (`Renderer::set_ao_debug`: the composite pass's value as grey,
//! the same function the blended pass uses); the pictures are the blended result.
//!
//! * Flat ground alone has the value 1 exactly, at pitch 45 and 80, at 1 and 4 samples, with the camera pointing
//!   anywhere (the main correctness test: a slope or the border of the screen must not darken itself).
//! * A box darkens its foot and not the ground three metres away; the radius is metres (twice the radius reaches
//!   further, a camera twice as far gives the same value for the same spot).
//! * A pixel across a depth edge keeps its value: the top of a low slab beside its dark foot (blur and upsample
//!   each on their own), and the ground far behind the top edge of a tower (no halo round a tall thing).
//! * The fade: where the radius is a few pixels across the darkening is less; past it the passes are not recorded
//!   and the picture is the old one.
//! * Off is the old picture bit for bit: no look, `enabled: false`, switched off again, strength 0, and past the
//!   fade zoom. The occlusion only darkens.
//! * The same at 1 and at 4 samples, after switching and after a resize; 4 then 1 gives the picture of 1.
//! * Goldens `tests/golden/ao_{msaa1,msaa4,only}_256.png`.
//!
//! Regenerate the goldens with `SF_UPDATE_GOLDEN=1 cargo test -p sf_render --test ao_gpu`; the pictures of the PR
//! with `SF_SAVE_SHOTS=<dir>`.

use std::path::PathBuf;

use glam::{Mat4, Vec3};
use sf_data::ao_look::{AoLook, EMBEDDED_AO_LOOK};
use sf_render::image::{self, Rgba8, Tolerance, compare};
use sf_render::scene::{MeshKind, PlaceholderCamera, SceneObject};
use sf_render::{GpuOptions, Renderer};

const SIZE: u32 = 256;

const TOLERANCE: Tolerance = Tolerance {
    channel: 12,
    max_ratio: 0.02,
};

fn renderer_of(w: u32, h: u32) -> Renderer {
    let mut r = Renderer::headless(w, h, &GpuOptions::software())
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(w, h, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_background([0, 0, 0]);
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

fn look() -> AoLook {
    AoLook::embedded()
}

/// The shipped look with `from` replaced by `to` once.
fn look_with(from: &str, to: &str) -> AoLook {
    assert!(EMBEDDED_AO_LOOK.contains(from), "{from}");
    AoLook::parse(&EMBEDDED_AO_LOOK.replacen(from, to, 1)).unwrap()
}

fn ground() -> SceneObject {
    SceneObject {
        mesh: MeshKind::Plane,
        transform: Mat4::from_scale(Vec3::new(400.0, 1.0, 400.0)),
        color: [0.2, 0.3, 0.1],
    }
}

/// A cube-mesh box standing on the ground at `(x, z)`, `w` wide, `h` high, `d` deep.
fn boxed(x: f32, z: f32, w: f32, h: f32, d: f32) -> SceneObject {
    SceneObject {
        mesh: MeshKind::Cube,
        transform: Mat4::from_translation(Vec3::new(x, 0.0, z))
            * Mat4::from_scale(Vec3::new(w, h, d)),
        color: [0.5, 0.45, 0.4],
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

fn pixel_of(vp: Mat4, world: Vec3) -> (u32, u32) {
    let c = vp * world.extend(1.0);
    let n = c.truncate() / c.w;
    let s = SIZE as f32;
    (
        ((n.x * 0.5 + 0.5) * s) as u32,
        ((0.5 - n.y * 0.5) * s) as u32,
    )
}

/// The occlusion a grey byte of the debug view stands for (the target is sRGB).
fn ao_of(byte: u8) -> f32 {
    let c = f32::from(byte) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn at(img: &Rgba8, x: u32, y: u32) -> f32 {
    ao_of(img.pixel(x, y)[0])
}

/// The mean occlusion in the 3 x 3 pixels round the place `world` lands on.
fn ao_near(img: &Rgba8, vp: Mat4, world: Vec3) -> f32 {
    let (x, y) = pixel_of(vp, world);
    let mut sum = 0.0;
    for dy in 0..3 {
        for dx in 0..3 {
            sum += at(img, x + dx - 1, y + dy - 1);
        }
    }
    sum / 9.0
}

/// A renderer of the scene `objects` seen by `vp`, with the occlusion of `look` (the debug view when `debug`).
fn scene(objects: &[SceneObject], vp: Mat4, ao: Option<AoLook>, debug: bool) -> Renderer {
    let mut r = renderer_of(SIZE, SIZE);
    r.set_scene(objects);
    r.set_view_proj(vp);
    r.set_ao(ao).expect("the occlusion is taken");
    r.set_ao_debug(debug);
    r
}

fn ao_image(objects: &[SceneObject], vp: Mat4, ao: AoLook, samples: u32) -> Rgba8 {
    let mut r = scene(objects, vp, Some(ao), true);
    if samples > 1 {
        assert_eq!(r.set_msaa(samples), samples, "the adapter takes {samples}");
    }
    render_checked(&mut r)
}

fn save(name: &str, img: &Rgba8) {
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        image::write_png(&dir.join(name), img).expect("write shot");
    }
}

// ---------------------------------------------------------------------------------------------
// The main correctness test and the shapes

#[test]
fn flat_ground_alone_has_the_value_one_exactly_at_pitch_45_and_80_at_1_and_4_samples() {
    for samples in [1, 4] {
        for pitch in [45.0, 80.0] {
            let vp = view(Vec3::ZERO, 14.0, pitch);
            let img = ao_image(&[ground()], vp, look(), samples);
            let bad = img
                .pixels
                .chunks_exact(4)
                .filter(|p| p[..3] != [255, 255, 255])
                .count();
            assert_eq!(
                bad, 0,
                "pitch {pitch}, {samples} samples: {bad} pixels of the flat ground are not 1"
            );
        }
    }
}

#[test]
fn flat_ground_is_one_with_every_tap_count_and_at_full_resolution() {
    let vp = view(Vec3::ZERO, 14.0, 45.0);
    for (from, to) in [
        ("samples: 8", "samples: 4"),
        ("samples: 8", "samples: 16"),
        ("half_res: true", "half_res: false"),
    ] {
        let img = ao_image(&[ground()], vp, look_with(from, to), 1);
        assert!(
            img.pixels
                .chunks_exact(4)
                .all(|p| p[..3] == [255, 255, 255]),
            "{to}"
        );
    }
}

/// Where the ground lies `d` metres in front of the front face (towards the camera) and beside the left face of
/// a box 1.6 wide and deep at the origin.
fn front(d: f32) -> Vec3 {
    Vec3::new(0.0, 0.0, 0.8 + d)
}

#[test]
fn a_box_darkens_its_foot_and_not_the_ground_three_metres_away() {
    let vp = view(Vec3::ZERO, 14.0, 45.0);
    let objects = [ground(), boxed(0.0, 0.0, 1.6, 1.2, 1.6)];
    let img = ao_image(&objects, vp, look(), 1);
    save("ao_only_box_pitch45.png", &img);
    let foot = ao_near(&img, vp, front(0.1));
    let near = ao_near(&img, vp, front(0.4));
    let beyond = ao_near(&img, vp, front(0.95));
    let far = ao_near(&img, vp, front(3.0));
    println!("foot {foot:.3}, 0.4 m {near:.3}, 0.95 m {beyond:.3}, 3 m {far:.3}");
    assert!(foot < 0.80, "the foot is dark: {foot}");
    assert!(
        foot < near && near < beyond + 1e-3,
        "it fades with the distance"
    );
    assert!(beyond > 0.97, "beyond the radius it is open: {beyond}");
    assert_eq!(far, 1.0, "the ground three metres away is not touched");
}

#[test]
fn the_radius_is_in_metres_a_wider_radius_reaches_further_and_a_farther_camera_sees_the_same_spot()
{
    let objects = [ground(), boxed(0.0, 0.0, 1.6, 1.2, 1.6)];
    let vp = view(Vec3::ZERO, 14.0, 45.0);
    let narrow = ao_image(&objects, vp, look(), 1);
    let wide = ao_image(&objects, vp, look_with("radius_m: 0.7", "radius_m: 1.4"), 1);
    let (n, w) = (
        ao_near(&narrow, vp, front(0.7)),
        ao_near(&wide, vp, front(0.7)),
    );
    println!("0.7 m from the foot: radius 0.7 -> {n:.3}, radius 1.4 -> {w:.3}");
    assert!(n > 0.97 && w < n - 0.03, "{n} against {w}");
    // The same spot 0.3 m from the foot with the camera twice as far: the radius is half as many pixels, the
    // value about the same.
    let vp2 = view(Vec3::ZERO, 28.0, 45.0);
    let far_cam = ao_image(&objects, vp2, look(), 1);
    let (a, b) = (
        ao_near(&narrow, vp, front(0.3)),
        ao_near(&far_cam, vp2, front(0.3)),
    );
    println!("0.3 m from the foot: camera at 14 m -> {a:.3}, at 28 m -> {b:.3}");
    assert!(a < 0.95 && b < 0.95, "both see the darkening");
    assert!((a - b).abs() < 0.12, "{a} against {b}");
}

#[test]
fn the_strength_scales_the_darkening_and_zero_is_none() {
    let objects = [ground(), boxed(0.0, 0.0, 1.6, 1.2, 1.6)];
    let vp = view(Vec3::ZERO, 14.0, 45.0);
    let at_strength = |s: &str| {
        let img = ao_image(&objects, vp, look_with("strength: 1.0", s), 1);
        ao_near(&img, vp, front(0.1))
    };
    let (zero, half, one, two) = (
        at_strength("strength: 0.0"),
        at_strength("strength: 0.5"),
        at_strength("strength: 1.0"),
        at_strength("strength: 2.0"),
    );
    println!("strength 0 {zero:.3}, 0.5 {half:.3}, 1 {one:.3}, 2 {two:.3}");
    assert_eq!(zero, 1.0);
    assert!(zero > half && half > one && one > two);
}

// ---------------------------------------------------------------------------------------------
// Depth edges

#[test]
fn the_top_of_a_low_slab_keeps_the_value_one_beside_its_dark_foot() {
    // The slab is 0.3 m high: its front face is a few pixels, so the top's edge is within reach of the foot's
    // dark pixels, for the blur and for the upsample alike.
    let objects = [ground(), boxed(0.0, 0.0, 2.0, 0.3, 2.0)];
    let vp = view(Vec3::ZERO, 14.0, 45.0);
    // `blur_sharpness 64` keeps the blur from crossing the edge by itself, so the upsample's own weights are
    // what is under test; the shipped sharpness tests both at once.
    for (name, ao) in [
        ("shipped", look()),
        (
            "upsample alone",
            look_with("blur_sharpness: 12.0", "blur_sharpness: 64.0"),
        ),
    ] {
        let img = ao_image(&objects, vp, ao, 1);
        save(
            &format!("ao_only_slab_{}.png", name.replace(' ', "_")),
            &img,
        );
        let foot = ao_near(&img, vp, Vec3::new(0.0, 0.0, 1.1));
        let top_a = at(
            &img,
            pixel_of(vp, Vec3::new(0.0, 0.3, 0.85)).0,
            pixel_of(vp, Vec3::new(0.0, 0.3, 0.85)).1,
        );
        let top_b = ao_near(&img, vp, Vec3::new(0.0, 0.3, 0.7));
        println!("{name}: foot {foot:.3}, top 0.15 m from the edge {top_a:.3}, 0.3 m {top_b:.3}");
        assert!(foot < 0.85, "{name}: the foot is dark: {foot}");
        assert!(
            top_a > 0.98,
            "{name}: the top beside the foot stays open: {top_a}"
        );
        assert!(top_b > 0.98, "{name}: {top_b}");
    }
}

#[test]
fn the_ground_far_behind_the_top_edge_of_a_tower_is_not_darkened_by_it() {
    // A tower 3 m tall: the ground that shows just above its top on the screen is more than 3 m behind it, far
    // beyond the radius, however near on the screen.
    let objects = [ground(), boxed(0.0, 0.0, 1.0, 3.0, 1.0)];
    let vp = view(Vec3::ZERO, 14.0, 45.0);
    let img = ao_image(&objects, vp, look(), 1);
    save("ao_only_tower.png", &img);
    let (x, y) = pixel_of(vp, Vec3::new(0.0, 3.0, -0.5));
    let mut worst = 1.0_f32;
    for dy in 1..=8 {
        worst = worst.min(at(&img, x, y - dy));
    }
    println!("the eight pixels above the tower's top edge: worst {worst:.3}");
    assert_eq!(worst, 1.0, "a halo round the tower's top");
    // The tower's own foot is dark, so the picture is not simply white.
    assert!(ao_near(&img, vp, Vec3::new(0.0, 0.0, 0.6)) < 0.85);
}

// ---------------------------------------------------------------------------------------------
// The fade and the skipped passes

#[test]
fn where_the_radius_is_a_few_pixels_the_darkening_is_less() {
    let objects = [ground(), boxed(0.0, 0.0, 1.6, 1.2, 1.6)];
    // 14 m away on a 256 pixel screen the radius is about 15 pixels. The shipped fade (4 to 1.5) is full there;
    // a fade from 17 to 14 pixels is about half.
    let vp = view(Vec3::ZERO, 14.0, 45.0);
    let shipped = ao_image(&objects, vp, look(), 1);
    let fading = ao_image(&objects, vp, fade_look(17.0, 14.0), 1);
    let (a, b) = (
        ao_near(&shipped, vp, front(0.1)),
        ao_near(&fading, vp, front(0.1)),
    );
    println!("radius about 15 pixels: shipped fade {a:.3}, fade from 17 to 14 {b:.3}");
    assert!(a < 0.85, "{a}");
    assert!(
        b > a + 0.03 && b < 0.999,
        "the fade lightens it: {a} against {b}"
    );
    // A fade whose `to` is above the radius takes it all away.
    let gone = ao_image(&objects, vp, fade_look(17.0, 16.5), 1);
    assert_eq!(ao_near(&gone, vp, front(0.1)), 1.0);
}

#[test]
fn far_past_the_fade_zoom_the_passes_are_not_recorded_and_the_picture_is_the_old_one() {
    let objects = [ground(), boxed(0.0, 0.0, 1.6, 1.2, 1.6)];
    // Recorded near, skipped far (400 m: 0.5 pixel), and the skipped picture is the one without the occlusion.
    {
        let mut near = scene(&objects, view(Vec3::ZERO, 14.0, 45.0), Some(look()), false);
        render_checked(&mut near);
        assert_eq!(near.draw_stats().ao_passes, sf_render::ao::PASSES);
    }
    let far_vp = view(Vec3::ZERO, 400.0, 45.0);
    let skipped = {
        let mut far = scene(&objects, far_vp, Some(look()), false);
        let img = render_checked(&mut far);
        assert_eq!(
            far.draw_stats().ao_passes,
            0,
            "past the fade zoom nothing is recorded"
        );
        img
    };
    let old = render_checked(&mut scene(&objects, far_vp, None, false));
    assert!(
        skipped.pixels == old.pixels,
        "skipped is the old picture, bit for bit"
    );
}

/// The shipped look with the fade from `from` to `to` pixels.
fn fade_look(from: f32, to: f32) -> AoLook {
    let mut l = look();
    l.fade_px.from = from;
    l.fade_px.to = to;
    l
}

// ---------------------------------------------------------------------------------------------
// Off is the old picture

#[test]
fn off_is_the_old_picture_bit_for_bit_and_the_occlusion_only_darkens() {
    let objects = [
        ground(),
        boxed(0.0, 0.0, 1.6, 1.2, 1.6),
        boxed(3.0, -1.0, 1.0, 0.6, 2.0),
    ];
    let vp = view(Vec3::ZERO, 14.0, 45.0);
    let mut r = scene(&objects, vp, None, false);
    let before = render_checked(&mut r);
    assert_eq!(r.draw_stats().ao_passes, 0);
    assert_eq!(r.ao_vram_bytes(), 0, "no targets while it is off");
    // Switched on: darker somewhere, never lighter.
    r.set_ao(Some(look())).unwrap();
    let on = render_checked(&mut r);
    assert_eq!(r.draw_stats().ao_passes, 5);
    assert!(r.ao_vram_bytes() > 0);
    let darker = before
        .pixels
        .iter()
        .zip(&on.pixels)
        .filter(|(b, o)| o < b)
        .count();
    let lighter = before
        .pixels
        .iter()
        .zip(&on.pixels)
        .filter(|(b, o)| o > b)
        .count();
    println!("on against off: {darker} bytes darker, {lighter} lighter");
    assert!(darker > 100 && lighter == 0);
    save("ao_box_pitch45_on.png", &on);
    save("ao_box_pitch45_off.png", &before);
    // Strength 0 blends `dst * 1 + 0`: the same bits.
    r.set_ao(Some(look_with("strength: 1.0", "strength: 0.0")))
        .unwrap();
    assert!(render_checked(&mut r).pixels == before.pixels, "strength 0");
    // `enabled: false` is no occlusion at all.
    r.set_ao(Some(look_with("enabled: true", "enabled: false")))
        .unwrap();
    assert!(r.ao_look().is_none());
    assert!(
        render_checked(&mut r).pixels == before.pixels,
        "enabled false"
    );
    // Switched on and off again.
    r.set_ao(Some(look())).unwrap();
    r.set_ao(None).unwrap();
    assert!(render_checked(&mut r).pixels == before.pixels, "off again");
    assert_eq!(r.ao_vram_bytes(), 0);
}

// ---------------------------------------------------------------------------------------------
// MSAA and resize

#[test]
fn it_works_at_1_and_4_samples_after_switching_and_after_a_resize() {
    let objects = [ground(), boxed(0.0, 0.0, 1.6, 1.2, 1.6)];
    let vp = view(Vec3::ZERO, 14.0, 45.0);
    let mut r = scene(&objects, vp, Some(look()), true);
    let one = render_checked(&mut r);
    assert_eq!(r.set_msaa(4), 4);
    let four = render_checked(&mut r);
    assert_eq!(r.draw_stats().ao_passes, 5);
    for (name, img) in [("1", &one), ("4", &four)] {
        let foot = ao_near(img, vp, front(0.1));
        let far = ao_near(img, vp, front(3.0));
        println!("{name} samples: foot {foot:.3}, far {far:.3}");
        assert!(foot < 0.8 && far == 1.0, "{name}");
    }
    // The two agree away from the edges of the box (the multisampled depth differs only there).
    let diff = compare(&four, &one, 40).expect("same size");
    println!(
        "1 against 4 samples: {} of {} pixels differ by more than 40",
        diff.differing, diff.total
    );
    assert!(diff.differing * 100 < diff.total, "the two views agree");
    assert_eq!(r.set_msaa(1), 1);
    let back = render_checked(&mut r);
    assert!(
        back.pixels == one.pixels,
        "4 then 1 gives the picture of 1, bit for bit"
    );
    // A resize makes the targets again (and the picture is of the new size).
    let before = r.ao_vram_bytes();
    r.resize(192, 192);
    let img = render_checked(&mut r);
    assert_eq!((img.width, img.height), (192, 192));
    assert_eq!(r.draw_stats().ao_passes, 5);
    assert!(r.ao_vram_bytes() < before);
    assert_eq!(
        r.ao_vram_bytes(),
        sf_render::ao::vram_bytes((192, 192), true)
    );
    // And at 4 samples after a resize.
    r.set_msaa(4);
    render_checked(&mut r);
    assert_eq!(r.draw_stats().ao_passes, 5);
}

// ---------------------------------------------------------------------------------------------
// Goldens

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

fn golden_scene() -> ([SceneObject; 4], Mat4) {
    (
        [
            ground(),
            boxed(-1.4, 0.4, 1.6, 1.2, 1.6),
            boxed(1.6, -0.6, 2.4, 0.5, 1.2),
            boxed(0.4, 2.6, 0.8, 2.2, 0.8),
        ],
        view(Vec3::new(0.0, 0.0, 0.5), 11.0, 50.0),
    )
}

#[test]
fn the_scene_with_the_occlusion_matches_the_goldens() {
    let (objects, vp) = golden_scene();
    for samples in [1, 4] {
        let mut r = scene(&objects, vp, Some(look()), false);
        if samples > 1 {
            r.set_msaa(samples);
        }
        let img = render_checked(&mut r);
        save(&format!("ao_msaa{samples}.png"), &img);
        golden(&format!("ao_msaa{samples}_256.png"), &img);
    }
    let only = ao_image(&objects, vp, look(), 1);
    golden("ao_only_256.png", &only);
}

// ---------------------------------------------------------------------------------------------
// Readability

/// The mean the readability test (`terrain_readability::AO_MEAN_FLOOR`) assumes the occlusion stays above.
const READABILITY_FLOOR: f32 = 0.85;

#[test]
fn the_mean_occlusion_over_a_unit_and_its_ground_stays_above_the_readability_floor() {
    // A tank-sized box (2.4 m wide, 0.9 m high, 3.6 m long) on the ground, at the game's pitch of about 46
    // degrees, and the screen rectangle that holds it with a ring of one radius of ground round it.
    let objects = [ground(), boxed(0.0, 0.0, 2.4, 0.9, 3.6)];
    let ring = 0.7;
    for pitch in [46.0, 60.0] {
        let vp = view(Vec3::new(0.0, 0.0, 0.0), 14.0, pitch);
        let img = ao_image(&objects, vp, look(), 1);
        save(&format!("ao_only_unit_pitch{pitch}.png"), &img);
        let (mut x0, mut y0, mut x1, mut y1) = (SIZE, SIZE, 0, 0);
        for &(x, z) in &[
            (-1.2 - ring, -1.8 - ring),
            (1.2 + ring, -1.8 - ring),
            (-1.2 - ring, 1.8 + ring),
            (1.2 + ring, 1.8 + ring),
        ] {
            for y in [0.0, 0.9] {
                let (px, py) = pixel_of(vp, Vec3::new(x, y, z));
                (x0, y0, x1, y1) = (x0.min(px), y0.min(py), x1.max(px), y1.max(py));
            }
        }
        let mut sum = 0.0;
        let mut n = 0;
        let mut darkest = 1.0_f32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let a = at(&img, x, y);
                sum += a;
                n += 1;
                darkest = darkest.min(a);
            }
        }
        let mean = sum / n as f32;
        println!("pitch {pitch}: mean {mean:.3} over {n} pixels, darkest {darkest:.3}");
        assert!(mean >= READABILITY_FLOOR, "pitch {pitch}: mean {mean}");
    }
}

// ---------------------------------------------------------------------------------------------
// More depth edges and far ground

#[test]
fn the_edge_of_a_unit_standing_before_a_dark_foot_keeps_its_value() {
    // Box A has a dark foot. Box B stands in front of it, nearer the camera by more than a metre: the pixels of
    // B's front face beside its left silhouette have the dark foot of A across the edge, a long way behind.
    let objects = [
        ground(),
        boxed(0.0, 0.0, 1.6, 1.2, 1.6),
        boxed(0.0, 1.7, 0.5, 1.2, 0.5),
    ];
    // One renderer draws every picture (its setup is most of the run time); the first picture is drawn again at the
    // end and must be the same bit for bit.
    let mut r = scene(&objects, view(Vec3::ZERO, 14.0, 45.0), None, false);
    let mut first_shot: Option<Rgba8> = None;
    for (name, ao) in [
        ("shipped", look()),
        (
            "upsample alone",
            look_with("blur_sharpness: 12.0", "blur_sharpness: 64.0"),
        ),
    ] {
        // The view moves by a quarter pixel at a time, so that the edge falls on both parities of the half
        // resolution texels.
        let mut worst = 1.0_f32;
        let mut foot = 1.0_f32;
        for step in 0..4 {
            let vp = view(Vec3::new(step as f32 * 0.012, 0.0, 0.0), 14.0, 45.0);
            r.set_view_proj(vp);
            r.set_ao(Some(ao)).expect("the occlusion is taken");
            r.set_ao_debug(true);
            let img = render_checked(&mut r);
            first_shot.get_or_insert_with(|| img.clone());
            r.set_ao(None).expect("the occlusion is off");
            r.set_ao_debug(false);
            let plain = render_checked(&mut r);
            save(
                &format!("ao_only_pair_{}.png", name.replace(' ', "_")),
                &img,
            );
            foot = foot.min(ao_near(&img, vp, Vec3::new(-0.45, 0.0, 0.95)));
            // B's face is the pixels of the row that are bluer than green (the ground is greener).
            let (x, y) = pixel_of(vp, Vec3::new(-0.25, 0.9, 1.95));
            let on_b = |x: u32| {
                let p = plain.pixel(x, y);
                p[2] > p[1]
            };
            let first = (x.saturating_sub(4)..x + 6)
                .find(|&x| on_b(x))
                .expect("B's face is in the row");
            for dx in 0..4 {
                assert!(on_b(first + dx), "{name}: the face runs on from its edge");
                worst = worst.min(at(&img, first + dx, y));
            }
        }
        println!("{name}: A's foot {foot:.3}, B's face by its left edge {worst:.3}");
        assert!(foot < 0.85, "{name}: {foot}");
        assert!(
            worst > 0.99,
            "{name}: the unit's edge is dimmed by the foot behind it: {worst}"
        );
    }
    // The bookend: the first picture again is the first picture, bit for bit.
    r.set_view_proj(view(Vec3::ZERO, 14.0, 45.0));
    r.set_ao(Some(look())).expect("the occlusion is taken");
    r.set_ao_debug(true);
    assert!(
        render_checked(&mut r).pixels == first_shot.expect("a first picture").pixels,
        "the first picture drawn again differs, a state leaked between the pictures"
    );
}

#[test]
fn far_flat_ground_is_one_at_the_depths_of_a_far_zoom_where_the_bias_is_what_holds_it() {
    // 150 m and 300 m away with the widest radius, so the passes still run: the depth buffer's steps are a
    // centimetre or more there, and the bias keeps them from reading as a slope.
    for dist in [150.0, 300.0] {
        let vp = view(Vec3::ZERO, dist, 45.0);
        let img = ao_image(
            &[ground()],
            vp,
            look_with("radius_m: 0.7", "radius_m: 3.0"),
            1,
        );
        let bad = img
            .pixels
            .chunks_exact(4)
            .filter(|p| p[..3] != [255, 255, 255])
            .count();
        println!("{dist} m: {bad} pixels of the flat ground are not 1");
        assert_eq!(bad, 0, "{dist} m");
    }
}

#[test]
fn a_step_under_the_bias_does_not_darken_and_one_above_it_does() {
    // The bias is 3 cm: a 2 cm plate (a decal, a track mark, a z-fight offset) is ground; a 10 cm plate is a step.
    let vp = view(Vec3::ZERO, 14.0, 45.0);
    let foot = |h: f32| {
        let img = ao_image(&[ground(), boxed(0.0, 0.0, 4.0, h, 4.0)], vp, look(), 1);
        ao_near(&img, vp, Vec3::new(0.0, 0.0, 2.0 + 0.05))
    };
    let (thin, thick) = (foot(0.02), foot(0.10));
    println!("foot of a 2 cm plate {thin:.3}, of a 10 cm plate {thick:.3}");
    assert!(thin > 0.99, "{thin}");
    assert!(thick < 0.97, "{thick}");
}
