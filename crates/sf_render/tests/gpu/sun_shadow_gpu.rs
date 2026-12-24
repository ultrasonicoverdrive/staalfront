//! WP11.11c: the sun shadow map on the GPU, on the built-in test scene (a ground plane, two cubes and a
//! pyramid, `scene::test_scene`).
//!
//! * Off is the default and switching it on and off again gives the picture of before, bit for bit.
//! * On, the ground on the far side of a cube from the sun is darker, the ground on its sun side is not
//!   (no acne on the plane, which is a caster and a receiver at once).
//! * The terrain receives it, a skinned unit casts the shadow of its pose, and a strength of 0 is off
//!   (sweep fixes).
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
    check_golden("sun_shadow_256.png", &actual);
}

fn check_golden(name: &str, actual: &Rgba8) {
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
        "golden diff: {} of {} pixels, max channel {}",
        diff.differing, diff.total, diff.max_channel
    );
    assert!(diff.within(TOLERANCE));
}

/// The terrain is a receiver (`terrain.wgsl`, `sun_visibility`): a tall block standing on the test map
/// throws a shadow over the terrain round it, and without the block the shadow on changes the terrain
/// by nothing worth seeing (no acne). Sweep fix of WP11.11c.
#[test]
fn the_terrain_receives_the_sun_shadow() {
    use sf_data::map::Map;
    use sf_render::camera::DVec2;
    use sf_render::glam::Mat4;
    use sf_render::scene::{MeshKind, SceneObject};
    use sf_render::{Camera, CameraConfig};

    let map =
        Map::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/test64"))
            .expect("test map");
    let mut cam = Camera::new(
        CameraConfig {
            map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
            far_margin: 0.25,
            ..CameraConfig::default()
        },
        SIZE,
        SIZE,
    );
    cam.set_zoom(0.2);
    cam.set_focus(DVec2::new(32.0, 32.0));
    // The camera's focus is in world metres: the block stands on it.
    let block = SceneObject {
        mesh: MeshKind::Cube,
        transform: Mat4::from_translation(Vec3::new(32.0, -10.0, 32.0))
            * Mat4::from_scale(Vec3::new(4.0, 40.0, 4.0)),
        color: [0.5, 0.5, 0.5],
    };
    let frame = |scene: &[SceneObject], sun: Option<SunShadow>| -> Rgba8 {
        let mut r = renderer();
        r.set_scene(scene);
        r.set_terrain(&map);
        r.set_view_proj(cam.view_proj());
        r.set_sun_shadow(sun);
        r.render_to_image().expect("render")
    };
    // Pixels at least 10 levels darker with the shadow on than off.
    let darker = |off: &Rgba8, on: &Rgba8| -> usize {
        off.pixels
            .chunks_exact(4)
            .zip(on.pixels.chunks_exact(4))
            .filter(|(a, b)| {
                let sum = |p: &[u8]| i32::from(p[0]) + i32::from(p[1]) + i32::from(p[2]);
                sum(a) - sum(b) >= 30
            })
            .count()
    };
    let (b_off, b_on) = (frame(&[block], None), frame(&[block], Some(day())));
    if let Some(dir) = std::env::var_os("SF_DEBUG_DIR") {
        let dir = PathBuf::from(dir);
        image::write_png(&dir.join("terrain_off.png"), &b_off).unwrap();
        image::write_png(&dir.join("terrain_on.png"), &b_on).unwrap();
    }
    let with_block = darker(&b_off, &b_on);
    let bare = darker(&frame(&[], None), &frame(&[], Some(day())));
    let total = (SIZE * SIZE) as usize;
    println!("terrain pixels darker: with the block {with_block}, bare {bare} of {total}");
    assert!(
        with_block > total / 50,
        "the block's shadow lies on the terrain: {with_block} of {total} pixels"
    );
    assert!(bare < total / 200, "bare terrain shadows itself: {bare}");
}

/// A skinned caster (`vs_skinned` in the shadow pass) throws the shadow of its pose, not of its rest
/// pose: the two-joint bar of `glb::skinned_writer`, standing on the test scene's ground, in the rest
/// pose and in frame 1 of `jump` (moved along +X). Sweep fix of WP11.11c.
#[test]
fn a_skinned_caster_throws_the_shadow_of_its_pose() {
    use sf_render::glam::Mat4;
    use sf_render::glb::{self, AxisConvention, load_glb, skinned_writer};
    use sf_render::model::{BUILTIN_MESHES, MeshId};
    use sf_render::scene::{Instance, test_scene};
    use sf_render::skin::AnimInstance;

    let model = load_glb(
        &skinned_writer::write(&skinned_writer::bar([0.9, 0.6, 0.1])),
        &AxisConvention::ENGINE,
    )
    .expect("the bar loads");
    let baked = model.levels[0]
        .parts
        .iter()
        .find(|p| p.name == "skin")
        .and_then(|p| p.mesh.animation.clone())
        .expect("baked clips");
    let jump = &baked.clips[baked.clip("jump").unwrap()];
    let jumped = AnimInstance {
        start: jump.start,
        frames: jump.frames,
        pos: 1.0,
        tone: 0.0,
    };
    // The bar 2 m high, made 0.4 m wide; `jump` frame 1 moves it 1 m (here 2 m) along +X.
    let foot = Vec3::new(-3.5, 0.0, 2.5);
    let scale = Vec3::new(2.0, 1.0, 2.0);
    let instance = Instance {
        model: (Mat4::from_translation(foot) * Mat4::from_scale(scale)).to_cols_array_2d(),
        color: [1.0; 4],
    };
    let set = glb::model_set(std::slice::from_ref(&model), &glb::DEFAULT_SWITCH_PX).unwrap();
    let frame = |anim: AnimInstance, sun: Option<SunShadow>| -> Rgba8 {
        let mut r = renderer();
        r.set_scene(&test_scene());
        r.set_model_meshes(set.extra_meshes());
        let id = MeshId(BUILTIN_MESHES as u16);
        r.set_mesh_instances(id, &[instance]);
        r.set_mesh_animation(id, &[anim]);
        r.set_sun_shadow(sun);
        let img = r.render_to_image().expect("render");
        if sun.is_some() {
            assert!(r.draw_stats().sun_shadow_draw_calls > 0);
        }
        img
    };
    // The sun travels (0.5, -0.8, 0.4): a point 1.5 m up throws its shadow (0.94, 0, 0.75) further on.
    let rest_spot = foot + Vec3::new(0.94, 0.0, 0.75);
    let jump_spot = rest_spot + Vec3::new(2.0, 0.0, 0.0);
    let off = frame(AnimInstance::REST, None);
    let rest = frame(AnimInstance::REST, Some(day()));
    let jumping = frame(jumped, Some(day()));
    let off_jump = frame(jumped, None);
    let drop = |off: &Rgba8, on: &Rgba8, at: Vec3| level(off, at) - level(on, at);
    let (r_r, r_j) = (drop(&off, &rest, rest_spot), drop(&off, &rest, jump_spot));
    let (j_r, j_j) = (
        drop(&off_jump, &jumping, rest_spot),
        drop(&off_jump, &jumping, jump_spot),
    );
    println!(
        "rest pose: {r_r:.1} at its spot, {r_j:.1} at the jump spot; jump: {j_r:.1}, {j_j:.1}"
    );
    assert!(r_r > 15.0, "the rest pose shadows its spot");
    assert!(r_j.abs() <= 2.0, "the rest pose leaves the jump spot lit");
    assert!(j_j > 15.0, "the jump pose shadows its spot");
    assert!(j_r.abs() <= 2.0, "the jump pose leaves the rest spot lit");
}

/// WP11.18a: with a shadow of its own the ground takes its own strength and its own soft edge, and what stands on it
/// keeps the other. A tall block throws its shadow over level terrain and over a flat slab (`scene.wgsl`, "a unit"):
/// in the core of the shadow the light is `1 - strength` of the sun plus the ambient for each, the edge on the ground
/// is wider than the one on the slab, and without `ground` the picture is the one of before, bit for bit.
#[test]
fn the_ground_takes_its_own_strength_and_a_softer_edge() {
    use sf_data::light_look::GroundShadow;
    use sf_data::map::Map;
    use sf_render::camera::DVec2;
    use sf_render::glam::Mat4;
    use sf_render::scene::{MeshKind, SceneObject};
    use sf_render::{Camera, CameraConfig};

    let map =
        Map::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/test64"))
            .expect("test map");
    const W: u32 = 512;
    let mut cam = Camera::new(
        CameraConfig {
            map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
            far_margin: 0.25,
            ..CameraConfig::default()
        },
        W,
        W,
    );
    cam.set_zoom(0.1);
    cam.set_focus(DVec2::new(32.0, 32.0));
    // A long wall along x and a sun that travels along +z only: the shadow's edge runs along x. West of the middle the
    // edge falls on the terrain, east of it on a slab level with the highest ground there.
    let top = |x: f32, z: f32| map.height_at(x, z);
    let mut high = f32::MIN;
    for k in 0..200 {
        high = high.max(top(32.0 + (k % 10) as f32, 28.0 + (k / 10) as f32));
    }
    let boxed = |centre: Vec3, size: Vec3| SceneObject {
        mesh: MeshKind::Cube,
        transform: Mat4::from_translation(centre - Vec3::new(0.0, size.y * 0.5, 0.0))
            * Mat4::from_scale(size),
        color: [0.5, 0.5, 0.5],
    };
    let scene = [
        boxed(
            Vec3::new(32.0, high + 1.0, 26.0),
            Vec3::new(40.0, 10.0, 1.0),
        ),
        boxed(
            Vec3::new(41.0, high - 0.5, 33.0),
            Vec3::new(14.0, 1.0, 12.0),
        ),
    ];
    let light = Lighting {
        direction: Vec3::new(0.0, -0.8, 0.8),
        color: Vec3::splat(0.6),
        ambient: Vec3::splat(0.2),
        ambient_ground: Vec3::splat(0.2),
        ..Lighting::default()
    };
    let mut r = Renderer::headless(W, W, &GpuOptions::software())
        .or_else(|_| Renderer::headless(W, W, &GpuOptions::test_hardware()))
        .expect("adapter");
    r.set_scene(&scene);
    r.set_terrain(&map);
    r.set_lighting(light);
    r.set_view_proj(cam.view_proj());
    let unit = SunShadow {
        strength: 0.4,
        softness: 1.0,
        ground: None,
        ..day()
    };
    let mut frame = |sun: Option<SunShadow>| {
        r.set_sun_shadow(sun);
        r.render_to_image().expect("render")
    };
    let off = frame(None);
    let plain = frame(Some(unit));
    let own = frame(Some(SunShadow {
        ground: Some(GroundShadow {
            strength: 0.8,
            softness: 12.0,
        }),
        ..unit
    }));
    if let Some(dir) = std::env::var_os("SF_DEBUG_DIR") {
        for (name, img) in [("off", &off), ("plain", &plain), ("own", &own)] {
            image::write_png(&PathBuf::from(&dir).join(format!("ground_{name}.png")), img).unwrap();
        }
    }
    // The light at a point of the picture over the light there without a shadow, along a line in z (mean of 9 columns).
    let lin = |b: u8| sf_render::grade::srgb8_to_linear(b);
    let line = |img: &Rgba8, x: f32, on: f32| -> Vec<f32> {
        (0..960)
            .map(|k| {
                let z = 27.0 + k as f32 * 0.0125;
                let (mut a, mut b) = (0.0, 0.0);
                for i in 0..9 {
                    let x = x + i as f32 * 0.3;
                    let y = if on.is_nan() { top(x, z) } else { on };
                    let c = cam.view_proj() * Vec3::new(x, y, z).extend(1.0);
                    let n = c.truncate() / c.w;
                    let s = W as f32;
                    let px = ((n.x * 0.5 + 0.5) * s) as u32;
                    let py = ((0.5 - n.y * 0.5) * s) as u32;
                    a += lin(img.pixel(px.min(W - 1), py.min(W - 1))[1]);
                    b += lin(off.pixel(px.min(W - 1), py.min(W - 1))[1]);
                }
                a / b
            })
            .collect()
    };
    // The core (the least light) and the width of the edge (samples between 20 % and 80 % of the way down).
    let measure = |v: &[f32]| {
        let core = v.iter().copied().fold(f32::MAX, f32::min);
        let edge = v
            .iter()
            .filter(|x| (0.2..0.8).contains(&((1.0 - **x) / (1.0 - core))))
            .count();
        (core, edge)
    };
    let ground = f32::NAN;
    let (g_plain, g_own) = (
        measure(&line(&plain, 30.0, ground)),
        measure(&line(&own, 30.0, ground)),
    );
    let (s_plain, s_own) = (
        measure(&line(&plain, 37.0, high)),
        measure(&line(&own, 37.0, high)),
    );
    println!("ground: core, edge {g_plain:?} -> {g_own:?}; slab: {s_plain:?} -> {s_own:?}");
    // The core on a level face: ambient 0.2 plus the sun 0.6 at 45 degrees times 1 - strength.
    let core = |strength: f32| {
        let sun = 0.6 * std::f32::consts::FRAC_1_SQRT_2;
        (0.2 + sun * (1.0 - strength)) / (0.2 + sun)
    };
    assert!((g_own.0 - core(0.8)).abs() < 0.04, "{}", core(0.8));
    assert!((g_plain.0 - core(0.4)).abs() < 0.04, "{}", core(0.4));
    assert!((s_own.0 - core(0.4)).abs() < 0.04, "{}", core(0.4));
    assert_eq!(s_plain, s_own, "the slab's shadow does not change");
    assert!(
        g_own.1 >= 2 * g_plain.1.max(1),
        "the ground's edge is softer"
    );
}

/// WP11.18a: the default test scene cannot show the ground's shadow (its plane is a mesh), so this golden is the block
/// of `the_terrain_receives_the_sun_shadow` in the `clear_day` light with its soft shadow on the terrain.
#[test]
fn the_soft_shadow_on_the_ground_matches_its_golden() {
    use sf_data::map::Map;
    use sf_render::camera::DVec2;
    use sf_render::glam::Mat4;
    use sf_render::scene::{MeshKind, SceneObject};
    use sf_render::{Camera, CameraConfig};
    let map =
        Map::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/test64"))
            .expect("test map");
    let mut cam = Camera::new(
        CameraConfig {
            map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
            far_margin: 0.25,
            ..CameraConfig::default()
        },
        SIZE,
        SIZE,
    );
    cam.set_zoom(0.05);
    cam.set_focus(DVec2::new(32.0, 32.0));
    let look = LightLook::embedded();
    let p = look.preset("clear_day").unwrap();
    let mut r = renderer();
    r.set_scene(&[SceneObject {
        mesh: MeshKind::Cube,
        transform: Mat4::from_translation(Vec3::new(30.0, map.height_at(30.0, 30.0), 30.0))
            * Mat4::from_scale(Vec3::new(4.0, 6.0, 4.0)),
        color: [0.5, 0.5, 0.5],
    }]);
    r.set_terrain(&map);
    r.set_view_proj(cam.view_proj());
    r.set_lighting(Lighting::from_params(&p.light));
    r.set_sun_shadow(Some(SunShadow::from_params(&p.shadow, &look.shadow_map)));
    check_golden("shadow_ground_soft_256.png", &r.render_to_image().unwrap());
}

/// A sun shadow of strength 0 is off: no shadow pass and the picture of without, bit for bit.
#[test]
fn a_shadow_of_strength_zero_is_off() {
    let mut r = renderer();
    let before = r.render_to_image().unwrap();
    let mut zero = day();
    zero.strength = 0.0;
    r.set_sun_shadow(Some(zero));
    let after = r.render_to_image().unwrap();
    assert_eq!(r.draw_stats().sun_shadow_draw_calls, 0, "no shadow pass");
    assert!(before.pixels == after.pixels, "the picture of without");
    // And back on from strength 0 builds the map.
    r.set_sun_shadow(Some(day()));
    r.render_to_image().unwrap();
    assert!(r.draw_stats().sun_shadow_draw_calls > 0);
}
