//! WP11.11f: the soft smoke on the GPU.
//!
//! * Without a flipbook, or with a flipbook and no puffs, the picture is the one of before, bit for bit
//!   (the older goldens do not move).
//! * The puffs are one instanced call in a pass of their own and change only their part of the picture.
//! * Soft: a puff sunk in the ground or standing behind a model is hidden, one that meets the ground shows
//!   less the wider the soft edge is, and one in front of a model covers it.
//! * Lit: the sun's direction and colour and the ambient of the light in force reach the puff.
//! * The same at 1 and at 4 samples: the pipeline and the depth it reads follow the scene's sample count,
//!   after switching, a resize and a new flipbook; 4 then 1 gives the picture of 1 bit for bit.
//! * A puff in the sun shadow of a block is darker than one in the sun, and only when `shadowed` (sweep fix).
//! * A golden of a scene with puffs over the ground and a model (`tests/golden/smoke_256.png`).
//!
//! Regenerate the golden with `SF_UPDATE_GOLDEN=1 cargo test -p sf_render --test smoke_gpu`.

use std::path::PathBuf;

use glam::{Mat4, Vec3};
use sf_data::map::Map;
use sf_data::smoke_look::{EMBEDDED_SMOKE_LOOK, SmokeLook};
use sf_render::camera::DVec2;
use sf_render::image::{self, Rgba8, Tolerance, compare};
use sf_render::scene::{Instance, Lighting, MeshKind};
use sf_render::smoke::{Flipbook, SmokeInstance, camera_axes};
use sf_render::sun_shadow::SunShadow;
use sf_render::{Camera, CameraConfig, GpuOptions, Renderer};

const SIZE: u32 = 256;

const TOLERANCE: Tolerance = Tolerance {
    channel: 12,
    max_ratio: 0.02,
};

fn renderer_of(w: u32, h: u32) -> Renderer {
    Renderer::headless(w, h, &GpuOptions::software())
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(w, h, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"))
}

fn renderer() -> Renderer {
    renderer_of(SIZE, SIZE)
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

fn test_map() -> Map {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/test64");
    Map::load(&dir).expect("committed test map loads")
}

fn map_camera(map: &Map, w: u32, h: u32) -> Camera {
    let cfg = CameraConfig {
        map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
        far_margin: 0.25,
        ..CameraConfig::default()
    };
    let mut c = Camera::new(cfg, w, h);
    c.set_zoom(0.35);
    c.set_focus(DVec2::new(32.0, 32.0));
    c
}

fn look() -> SmokeLook {
    SmokeLook::embedded()
}

fn book() -> Flipbook {
    Flipbook::placeholder(&look().placeholder)
}

/// The shipped look with `from` replaced by `to` once.
fn look_with(from: &str, to: &str) -> SmokeLook {
    assert!(EMBEDDED_SMOKE_LOOK.contains(from), "{from}");
    SmokeLook::parse(&EMBEDDED_SMOKE_LOOK.replacen(from, to, 1)).unwrap()
}

/// A terrain, the camera over its middle, and the flipbook.
fn scene(r: &mut Renderer, map: &Map) {
    r.set_terrain(map);
    r.set_view_proj(map_camera(map, r.size().0, r.size().1).view_proj());
    r.set_smoke_flipbook(&book(), &look())
        .expect("the flipbook is taken");
}

/// A puff of `d` metres across, white-grey, with the density of frame 5 and an alpha that makes it
/// opaque wherever the flipbook has any density (`opaque`) or an ordinary one.
fn puff(at: Vec3, d: f32, opaque: bool) -> SmokeInstance {
    SmokeInstance {
        position_size: [at.x, at.y, at.z, d],
        tint: [0.8, 0.8, 0.8, if opaque { 1000.0 } else { 0.9 }],
        anim: [5.0, 0.0, 0.0, 0.0],
    }
}

fn ground_at(map: &Map, x: f32, z: f32, up: f32) -> Vec3 {
    Vec3::new(x, map.height_at(x, z) + up, z)
}

fn differing(a: &Rgba8, b: &Rgba8) -> usize {
    a.pixels
        .chunks_exact(4)
        .zip(b.pixels.chunks_exact(4))
        .filter(|(p, q)| p != q)
        .count()
}

fn luma(img: &Rgba8, x: u32, y: u32) -> f32 {
    let p = img.pixel(x, y);
    (f32::from(p[0]) + f32::from(p[1]) + f32::from(p[2])) / 3.0
}

/// The sum over the picture of how much each pixel's luma differs from `bare`'s.
fn mass(img: &Rgba8, bare: &Rgba8) -> f32 {
    (0..img.height)
        .flat_map(|y| (0..img.width).map(move |x| (x, y)))
        .map(|(x, y)| (luma(img, x, y) - luma(bare, x, y)).abs())
        .sum()
}

/// The pixel a world point lands on.
fn pixel_of(map: &Map, p: Vec3) -> (u32, u32) {
    let c = map_camera(map, SIZE, SIZE).view_proj() * p.extend(1.0);
    let n = c.truncate() / c.w;
    (
        ((n.x * 0.5 + 0.5) * SIZE as f32) as u32,
        ((0.5 - n.y * 0.5) * SIZE as f32) as u32,
    )
}

fn forward(map: &Map) -> Vec3 {
    camera_axes(map_camera(map, SIZE, SIZE).view_proj()).2
}

#[test]
fn nothing_changes_without_smoke() {
    let map = test_map();
    let mut r = renderer();
    r.set_terrain(&map);
    r.set_view_proj(map_camera(&map, SIZE, SIZE).view_proj());
    let before = render_checked(&mut r);
    // Puffs handed over without a flipbook are not drawn.
    r.set_smoke(&[puff(ground_at(&map, 32.0, 32.0, 3.0), 6.0, false)]);
    let no_book = render_checked(&mut r);
    assert_eq!(r.draw_stats().smoke_draw_calls, 0);
    assert!(before.pixels == no_book.pixels);
    // A flipbook and no puffs: no pass, nothing changed.
    r.set_smoke_flipbook(&book(), &look()).unwrap();
    r.set_smoke(&[]);
    let empty = render_checked(&mut r);
    assert_eq!(r.draw_stats().smoke_draw_calls, 0);
    assert!(
        before.pixels == empty.pixels,
        "a flipbook alone changes no pixel"
    );
}

#[test]
fn the_puffs_are_one_call_and_change_only_their_part_of_the_picture() {
    let map = test_map();
    let mut r = renderer();
    scene(&mut r, &map);
    let before = render_checked(&mut r);
    let puffs = [
        puff(ground_at(&map, 30.0, 32.0, 3.0), 6.0, false),
        puff(ground_at(&map, 34.0, 32.0, 4.0), 5.0, false),
        puff(ground_at(&map, 32.0, 35.0, 2.5), 4.0, false),
    ];
    r.set_smoke(&puffs);
    let after = render_checked(&mut r);
    let s = r.draw_stats();
    assert_eq!((s.smoke_draw_calls, s.smoke_instances), (1, 3));
    assert!(s.total_draw_calls() > s.smoke_draw_calls, "{s:?}");
    let n = differing(&before, &after);
    assert!(n > 400, "the puffs are seen: {n} pixels changed");
    // A corner of the picture that no puff reaches is as before.
    for (x, y) in [(2, 2), (SIZE - 3, 2), (2, SIZE - 3), (SIZE - 3, SIZE - 3)] {
        assert_eq!(before.pixel(x, y), after.pixel(x, y), "({x}, {y})");
    }
    // Back to none: the picture of before.
    r.set_smoke(&[]);
    let again = render_checked(&mut r);
    assert!(before.pixels == again.pixels);
    assert_eq!(r.draw_stats().smoke_draw_calls, 0);
}

#[test]
fn a_puff_in_the_ground_or_behind_a_model_is_hidden_and_one_in_front_covers_it() {
    let map = test_map();
    let mut r = renderer();
    scene(&mut r, &map);
    let bare = render_checked(&mut r);
    // Sunk 6 m into the ground: the terrain is nearer than the whole puff.
    r.set_smoke(&[puff(ground_at(&map, 32.0, 32.0, -6.0), 4.0, true)]);
    let sunk = render_checked(&mut r);
    assert_eq!(r.draw_stats().smoke_instances, 1, "it is drawn, and hidden");
    assert!(
        bare.pixels == sunk.pixels,
        "{} pixels",
        differing(&bare, &sunk)
    );
    // The same puff well over the ground shows.
    r.set_smoke(&[puff(ground_at(&map, 32.0, 32.0, 6.0), 4.0, true)]);
    let high = render_checked(&mut r);
    assert!(differing(&bare, &high) > 100);

    // A model: a puff 3 m behind it (from the camera) is hidden, one 3 m in front covers it.
    let middle = ground_at(&map, 32.0, 32.0, 1.0);
    let cube = Instance {
        model: (Mat4::from_translation(middle) * Mat4::from_scale(Vec3::splat(2.0)))
            .to_cols_array_2d(),
        color: [0.9, 0.9, 0.2, 1.0],
    };
    r.set_instances(MeshKind::Cube, &[cube]);
    r.set_smoke(&[]);
    let model = render_checked(&mut r);
    let f = forward(&map);
    r.set_smoke(&[puff(middle + f * 3.0, 2.0, true)]);
    let behind = render_checked(&mut r);
    let (px, py) = pixel_of(&map, middle);
    assert_eq!(model.pixel(px, py), behind.pixel(px, py));
    r.set_smoke(&[puff(middle - f * 3.0, 2.0, true)]);
    let front = render_checked(&mut r);
    let (a, b) = (model.pixel(px, py), front.pixel(px, py));
    assert_ne!(a, b, "the puff in front of the cube covers it");
    assert!(
        (luma(&model, px, py) - luma(&front, px, py)).abs() > 20.0,
        "{a:?} -> {b:?}"
    );
}

#[test]
fn a_puff_that_meets_the_ground_shows_less_the_wider_its_soft_edge() {
    let map = test_map();
    let mut r = renderer();
    scene(&mut r, &map);
    let bare = render_checked(&mut r);
    // Its middle on the ground: half of it is in the terrain.
    let puffs = [puff(ground_at(&map, 32.0, 32.0, 0.0), 8.0, false)];
    let mut masses = Vec::new();
    for fade in ["fade_m: 0.05", "fade_m: 1.2", "fade_m: 4.0"] {
        let l = look_with("fade_m: 1.2", fade);
        r.set_smoke_flipbook(&book(), &l).unwrap();
        r.set_smoke(&puffs);
        let img = render_checked(&mut r);
        masses.push(mass(&img, &bare));
    }
    assert!(
        masses[0] > masses[1] * 1.02 && masses[1] > masses[2] * 1.2,
        "the wider the soft edge the less of the puff shows: {masses:?}"
    );
    assert!(masses[2] > 0.0, "and it still shows");
}

/// The mean luma and mean colour of a box of the picture.
fn box_mean(img: &Rgba8, (cx, cy): (i32, i32), half: i32) -> [f32; 3] {
    let mut sum = [0.0f32; 3];
    let mut n = 0.0;
    for y in (cy - half)..=(cy + half) {
        for x in (cx - half)..=(cx + half) {
            let p = img.pixel(x as u32, y as u32);
            for (s, c) in sum.iter_mut().zip(p) {
                *s += f32::from(c);
            }
            n += 1.0;
        }
    }
    sum.map(|s| s / n)
}

fn sum3(c: [f32; 3]) -> f32 {
    c[0] + c[1] + c[2]
}

#[test]
fn the_light_in_force_reaches_the_puff() {
    let map = test_map();
    let mut r = renderer();
    scene(&mut r, &map);
    let at = ground_at(&map, 32.0, 32.0, 6.0);
    // Opaque wherever the flipbook has density: the pixels in the puff's middle are the puff's own.
    r.set_smoke(&[puff(at, 8.0, true)]);
    let (cx, cy) = pixel_of(&map, at);
    let right = camera_axes(map_camera(&map, SIZE, SIZE).view_proj()).0;
    let radius_px = {
        let (x, _) = pixel_of(&map, at + right * 4.0);
        (x as i32 - cx as i32).max(6)
    };
    let centre = (cx as i32, cy as i32);
    let left_box = (centre.0 - radius_px / 4, centre.1);
    let right_box = (centre.0 + radius_px / 4, centre.1);
    let half = (radius_px / 8).max(2);

    let day = Lighting::default();
    // The sun travels along the camera's right: it stands to the left, so the left of the puff is lit.
    let from_left = Lighting {
        direction: right * 0.9 + Vec3::new(0.0, -0.4, 0.0),
        ambient: Vec3::splat(0.05),
        ambient_ground: Vec3::splat(0.05),
        ..day
    };
    let from_right = Lighting {
        direction: -right * 0.9 + Vec3::new(0.0, -0.4, 0.0),
        ..from_left
    };
    r.set_lighting(from_left);
    let a = render_checked(&mut r);
    r.set_lighting(from_right);
    let b = render_checked(&mut r);
    let (al, ar) = (
        sum3(box_mean(&a, left_box, half)),
        sum3(box_mean(&a, right_box, half)),
    );
    let (bl, br) = (
        sum3(box_mean(&b, left_box, half)),
        sum3(box_mean(&b, right_box, half)),
    );
    assert!(
        al > ar + 12.0,
        "sun on the left: left {al:.0}, right {ar:.0}"
    );
    assert!(
        br > bl + 12.0,
        "sun on the right: left {bl:.0}, right {br:.0}"
    );

    // A dimmer light is a darker puff, a red sun a redder one.
    r.set_lighting(day);
    let full = sum3(box_mean(&render_checked(&mut r), centre, half));
    r.set_lighting(Lighting {
        color: day.color * 0.25,
        ambient: day.ambient * 0.25,
        ambient_ground: day.ambient_ground * 0.25,
        ..day
    });
    let dim = sum3(box_mean(&render_checked(&mut r), centre, half));
    assert!(dim < full * 0.6, "dim {dim:.0}, full {full:.0}");
    r.set_lighting(Lighting {
        color: Vec3::new(2.0, 0.15, 0.1),
        ambient: Vec3::splat(0.02),
        ambient_ground: Vec3::splat(0.02),
        ..day
    });
    let red = box_mean(&render_checked(&mut r), centre, half);
    assert!(red[0] > red[2] + 25.0, "a red sun: {red:?}");
}

#[test]
fn the_looks_light_numbers_change_the_puff() {
    let map = test_map();
    let at = ground_at(&map, 32.0, 32.0, 6.0);
    let (cx, cy) = pixel_of(&map, at);
    let mut r = renderer();
    scene(&mut r, &map);
    r.set_smoke(&[puff(at, 8.0, true)]);
    let mean = |r: &mut Renderer| sum3(box_mean(&render_checked(r), (cx as i32, cy as i32), 3));
    let base = mean(&mut r);
    let mut with = |from: &str, to: &str| {
        r.set_smoke_flipbook(&book(), &look_with(from, to)).unwrap();
        mean(&mut r)
    };
    assert!(
        with("sun: 1.0", "sun: 0.0") < base - 10.0,
        "no sun is darker"
    );
    assert!(
        with("ambient: 1.0", "ambient: 0.0") < base - 10.0,
        "no ambient is darker"
    );
    assert!(
        with("sun: 1.0", "sun: 3.0") > base + 10.0,
        "more sun is brighter"
    );
}

#[test]
fn smoke_is_accepted_at_four_samples_stays_soft_and_four_then_one_is_the_old_picture() {
    let map = test_map();
    let mut r = renderer();
    scene(&mut r, &map);
    let bare_one = render_checked(&mut r);
    let puffs = [
        puff(ground_at(&map, 30.0, 32.0, 3.0), 6.0, false),
        puff(ground_at(&map, 34.0, 32.0, 0.0), 6.0, false),
    ];
    r.set_smoke(&puffs);
    let one = render_checked(&mut r);
    assert_eq!(r.draw_stats().smoke_draw_calls, 1);

    // Switching on makes the pipeline and the depth group again for the count (wgpu refuses a draw whose
    // layout and texture differ in sample count).
    r.set_msaa(4);
    let s = r.scene_sample_counts();
    assert_eq!((s.requested, s.depth, s.colour, s.hdr), (4, 4, 4, 1));
    let four = render_checked(&mut r);
    assert_eq!(r.draw_stats().smoke_draw_calls, 1, "drawn at 4 samples");
    let diff = compare(&one, &four, 40).unwrap();
    assert!(
        diff.ratio() < 0.12,
        "same picture, softer edges: {} of {}",
        diff.differing,
        diff.total
    );
    assert!(one.pixels != four.pixels);

    // At 4 samples a puff in the ground is still hidden and one over it still shows.
    r.set_smoke(&[]);
    let bare_four = render_checked(&mut r);
    r.set_smoke(&[puff(ground_at(&map, 32.0, 32.0, -6.0), 4.0, true)]);
    let sunk = render_checked(&mut r);
    assert!(bare_four.pixels == sunk.pixels, "hidden at 4 samples");
    r.set_smoke(&[puff(ground_at(&map, 32.0, 32.0, 6.0), 4.0, true)]);
    assert!(differing(&bare_four, &render_checked(&mut r)) > 100);

    // A new flipbook and a new terrain while on use the count too.
    r.set_smoke_flipbook(&book(), &look()).unwrap();
    r.set_terrain(&map);
    r.set_view_proj(map_camera(&map, SIZE, SIZE).view_proj());
    r.set_smoke(&puffs);
    render_checked(&mut r);
    assert_eq!(r.draw_stats().smoke_draw_calls, 1);

    // A resize: the depth is made again and the smoke reads the new one.
    r.resize(200, 120);
    r.set_view_proj(map_camera(&map, 200, 120).view_proj());
    let img = render_checked(&mut r);
    assert_eq!((img.width, img.height), (200, 120));
    assert_eq!(r.draw_stats().smoke_draw_calls, 1);

    // Off again: the picture of 1x, bit for bit (with and without puffs).
    r.resize(SIZE, SIZE);
    r.set_view_proj(map_camera(&map, SIZE, SIZE).view_proj());
    r.set_msaa(1);
    r.set_smoke(&puffs);
    let back = render_checked(&mut r);
    assert!(one.pixels == back.pixels);
    r.set_smoke(&[]);
    assert!(bare_one.pixels == render_checked(&mut r).pixels);
}

#[test]
fn a_flipbook_given_while_four_samples_are_on_is_drawn() {
    let map = test_map();
    let mut r = renderer();
    r.set_msaa(4);
    r.set_terrain(&map);
    r.set_view_proj(map_camera(&map, SIZE, SIZE).view_proj());
    let bare = render_checked(&mut r);
    r.set_smoke_flipbook(&book(), &look()).unwrap();
    r.set_smoke(&[puff(ground_at(&map, 32.0, 32.0, 4.0), 6.0, false)]);
    let img = render_checked(&mut r);
    assert_eq!(r.draw_stats().smoke_draw_calls, 1);
    assert!(differing(&bare, &img) > 100);
}

#[test]
fn the_scene_with_smoke_matches_the_golden() {
    let map = test_map();
    let mut r = renderer();
    scene(&mut r, &map);
    let cube = Instance {
        model: (Mat4::from_translation(ground_at(&map, 31.0, 33.0, 1.0))
            * Mat4::from_scale(Vec3::splat(2.0)))
        .to_cols_array_2d(),
        color: [0.7, 0.3, 0.2, 1.0],
    };
    r.set_instances(MeshKind::Cube, &[cube]);
    r.set_smoke(&[
        puff(ground_at(&map, 28.0, 30.0, 0.5), 7.0, false),
        puff(ground_at(&map, 33.0, 30.0, 2.5), 6.0, false),
        puff(ground_at(&map, 37.0, 31.0, 4.5), 5.0, false),
        puff(ground_at(&map, 31.0, 33.0, 3.5), 4.0, false),
    ]);
    let actual = render_checked(&mut r);
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/smoke_256.png");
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

/// A puff is a receiver of the sun shadow when the look says `shadowed` (`smoke.wgsl`, `sun_visibility`
/// at the puff's centre, WP11.11c): an opaque puff in the shadow of a block is darker with the shadow on
/// than off; with `shadowed: false` the shadow does not reach it. Sweep fix of WP11.11f.
#[test]
fn a_puff_in_the_sun_shadow_is_darker_only_when_shadowed() {
    let map = test_map();
    // The sun travels (0.5, -0.8, 0.4): traced back towards the sun, the puff's centre 2 m over the
    // ground at (32, 32) passes (27, +18 m, 28), inside a 22 m block standing there.
    let block = Instance {
        model: (Mat4::from_translation(Vec3::new(27.0, map.height_at(27.0, 28.0) - 2.0, 28.0))
            * Mat4::from_scale(Vec3::new(2.5, 22.0, 2.5)))
        .to_cols_array_2d(),
        color: [0.5, 0.5, 0.5, 1.0],
    };
    let centre = ground_at(&map, 32.0, 32.0, 2.0);
    let (px, py) = pixel_of(&map, centre);
    let shot = |look: &SmokeLook, sun: Option<SunShadow>| {
        let mut r = renderer();
        r.set_terrain(&map);
        r.set_view_proj(map_camera(&map, SIZE, SIZE).view_proj());
        r.set_smoke_flipbook(&book(), look)
            .expect("the flipbook is taken");
        r.set_instances(MeshKind::Cube, &[block]);
        r.set_smoke(&[puff(centre, 3.0, true)]);
        r.set_sun_shadow(sun);
        luma(&render_checked(&mut r), px, py)
    };
    let shadowed = look();
    let (lit, dark) = (shot(&shadowed, None), shot(&shadowed, Some(day())));
    let plain = look_with("shadowed: true", "shadowed: false");
    let (p_lit, p_on) = (shot(&plain, None), shot(&plain, Some(day())));
    println!("shadowed puff {lit:.1} -> {dark:.1}; unshadowed puff {p_lit:.1} -> {p_on:.1}");
    // Measured 160.3 -> 140.7 (the ambient and the sky stay).
    assert!(dark < lit * 0.92, "the shadow darkens the puff");
    assert!(
        (p_on - p_lit).abs() <= 1.0,
        "`shadowed: false` keeps it lit"
    );
}

/// The `day` shadow of the shipped light look.
fn day() -> SunShadow {
    let look = sf_data::light_look::LightLook::embedded();
    SunShadow::from_params(&look.preset("day").unwrap().shadow, &look.shadow_map)
}

#[test]
fn a_near_puff_is_drawn_over_a_far_puff_whatever_the_buffer_order() {
    use sf_render::smoke::{SortScratch, sort_back_to_front};

    let map = test_map();
    let vp = map_camera(&map, SIZE, SIZE).view_proj();
    let f = forward(&map);
    let mid = ground_at(&map, 32.0, 32.0, 6.0);
    let (px, py) = pixel_of(&map, mid);

    let near = SmokeInstance {
        position_size: [mid.x - f.x * 2.0, mid.y - f.y * 2.0, mid.z - f.z * 2.0, 8.0],
        tint: [0.95, 0.90, 0.80, 0.85],
        anim: [0.0, 0.0, 0.25, 0.0],
    };
    let far = SmokeInstance {
        position_size: [mid.x + f.x * 2.0, mid.y + f.y * 2.0, mid.z + f.z * 2.0, 8.0],
        tint: [0.10, 0.12, 0.14, 0.85],
        anim: [0.0, 0.0, 0.75, 0.0],
    };

    let mut r = renderer();
    scene(&mut r, &map);

    let mut scratch = SortScratch::default();
    let mut order_a = vec![far, near];
    sort_back_to_front(&mut order_a, vp, &mut scratch);
    r.set_smoke(&order_a);
    let img_a = render_checked(&mut r);

    let mut order_b = vec![near, far];
    sort_back_to_front(&mut order_b, vp, &mut scratch);
    r.set_smoke(&order_b);
    let img_b = render_checked(&mut r);

    assert_eq!(
        img_a.pixels, img_b.pixels,
        "sorted [far, near] and [near, far] must be byte-equal"
    );

    let unsorted = vec![near, far];
    r.set_smoke(&unsorted);
    let img_u = render_checked(&mut r);

    let pa = img_a.pixel(px, py);
    let pu = img_u.pixel(px, py);
    let near_luma = luma(&img_a, px, py);
    let unsorted_luma = luma(&img_u, px, py);
    assert!(
        near_luma > unsorted_luma + 8.0,
        "expected near pale puff on top: sorted={pa:?} ({near_luma:.1}) vs unsorted={pu:?} ({unsorted_luma:.1})"
    );
}

#[test]
#[ignore]
fn write_crossing_columns_pictures() {
    use sf_render::smoke::{SortScratch, sort_back_to_front};

    let size = 512u32;
    let map = test_map();
    let mut cam = map_camera(&map, size, size);
    cam.set_zoom(0.55);
    cam.set_focus(DVec2::new(32.0, 12.0));
    let vp = cam.view_proj();
    let (right, up, f) = camera_axes(vp);
    let mid = ground_at(&map, 32.0, 12.0, 5.0);
    let mut puffs = Vec::new();
    for i in 0..8 {
        let s = (i as f32 - 3.5) * 2.2;
        // Pale near column (top-left to bottom-right)
        let p_near = mid - f * 3.0 + right * (s * 0.7) + up * (-s * 0.7);
        puffs.push(SmokeInstance {
            position_size: [p_near.x, p_near.y, p_near.z, 5.0],
            tint: [0.92, 0.88, 0.80, 0.90],
            anim: [(i as f32) * 1.5, 0.0, 0.1 + (i as f32) * 0.07, 0.0],
        });
        // Dark far column (bottom-left to top-right)
        let p_far = mid + f * 3.0 + right * (s * 0.7) + up * (s * 0.7);
        puffs.push(SmokeInstance {
            position_size: [p_far.x, p_far.y, p_far.z, 5.0],
            tint: [0.10, 0.11, 0.13, 0.90],
            anim: [(i as f32) * 1.5, 0.0, 0.2 + (i as f32) * 0.07, 0.0],
        });
    }
    // Interleave so unsorted puts far over near at crossing
    let mut unsorted = Vec::with_capacity(puffs.len());
    for pair in puffs.chunks_exact(2) {
        unsorted.push(pair[0]); // near first
        unsorted.push(pair[1]); // far second (drawn on top when unsorted)
    }

    let mut r = renderer_of(size, size);
    r.set_terrain(&map);
    r.set_view_proj(vp);
    r.set_smoke_flipbook(&book(), &look()).expect("flipbook");

    let out_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/screenshots/wp11.11q0");
    std::fs::create_dir_all(&out_dir).expect("mkdir");

    r.set_smoke(&unsorted);
    let img_u = render_checked(&mut r);
    image::write_png(&out_dir.join("smoke_crossing_unsorted.png"), &img_u).expect("write unsorted");

    let mut sorted = unsorted.clone();
    let mut scratch = SortScratch::default();
    sort_back_to_front(&mut sorted, vp, &mut scratch);
    r.set_smoke(&sorted);
    let img_s = render_checked(&mut r);
    image::write_png(&out_dir.join("smoke_crossing_sorted.png"), &img_s).expect("write sorted");
}
