//! WP11.11d: MSAA 4x on the scene pass.
//!
//! * Off (1 sample) is the default, and 4 then 1 again gives the picture of before, bit for bit.
//! * Every target and pipeline of the scene pass agrees on the sample count: the depth buffer and the
//!   multisampled colour target have the setting's count, the HDR target it resolves into has one, and
//!   a frame with everything the scene pass draws (scene, terrain, cell grid, units, skinned units,
//!   contact shadows, particles, sun shadow) is accepted by wgpu's validation at 4 samples, after
//!   switching on and off, after a new terrain and after a resize.
//! * 4x is smoother than 1x on an edge (more distinct colours on the silhouettes), stays the same picture
//!   (the resolve reached the HDR target), and matches the golden `tests/golden/msaa4_256.png`.
//!
//! Regenerate the golden with `SF_UPDATE_GOLDEN=1 cargo test -p sf_render --test msaa_gpu`.

use std::collections::BTreeSet;
use std::path::PathBuf;

use glam::{Mat4, Vec3};
use sf_data::map::Map;
use sf_render::camera::DVec2;
use sf_render::glb::skinned_writer;
use sf_render::glb::{self, AxisConvention, load_glb};
use sf_render::image::{self, Rgba8, Tolerance, compare};
use sf_render::model::{BUILTIN_MESHES, MeshId};
use sf_render::scene::Instance;
use sf_render::{
    Camera, CameraConfig, DebugView, EffectInstance, GpuOptions, Renderer, ShadowInstance,
};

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

/// Render under a validation error scope: a pipeline whose sample count differs from the pass's
/// attachments is a validation error, which must fail the test with its message.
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

fn distinct_colours(img: &Rgba8) -> usize {
    let mut set = BTreeSet::new();
    for y in 0..img.height {
        for x in 0..img.width {
            set.insert(img.pixel(x, y));
        }
    }
    set.len()
}

#[test]
fn off_is_the_default_and_four_then_one_is_the_old_picture() {
    let mut r = renderer();
    assert_eq!(r.msaa(), 1, "off is the renderer's default");
    let before = r.render_to_image().unwrap();
    assert_eq!(r.set_msaa(4), 4);
    assert_eq!(r.msaa(), 4);
    let on = r.render_to_image().unwrap();
    assert!(on.pixels != before.pixels, "4x changes the edges");
    assert_eq!(r.set_msaa(1), 1);
    let off = r.render_to_image().unwrap();
    assert!(
        before.pixels == off.pixels,
        "switched off again is the picture of before, bit for bit"
    );
}

#[test]
fn only_one_and_four_are_offered() {
    let mut r = renderer();
    assert_eq!(sf_render::MSAA_SAMPLES, [1, 4]);
    for refused in [0, 2, 3, 8, 16] {
        assert!(!r.msaa_supported(refused), "{refused}");
        assert_eq!(r.set_msaa(refused), 1, "{refused} stays at 1");
    }
    assert!(
        r.msaa_supported(4),
        "the software adapter renders 4 samples"
    );
    assert_eq!(r.set_msaa(4), 4);
    assert_eq!(r.set_msaa(2), 1, "a refused count goes back to off");
}

#[test]
fn the_targets_of_the_scene_pass_agree_on_the_sample_count() {
    let mut r = renderer();
    let s = r.scene_sample_counts();
    assert_eq!((s.requested, s.depth, s.colour, s.hdr), (1, 1, 1, 1));
    r.set_msaa(4);
    let s = r.scene_sample_counts();
    assert_eq!(
        (s.requested, s.depth, s.colour, s.hdr),
        (4, 4, 4, 1),
        "depth and colour multisampled, the HDR target they resolve into is not"
    );
    r.resize(200, 120);
    let s = r.scene_sample_counts();
    assert_eq!((s.requested, s.depth, s.colour, s.hdr), (4, 4, 4, 1));
    r.set_msaa(1);
    let s = r.scene_sample_counts();
    assert_eq!((s.requested, s.depth, s.colour, s.hdr), (1, 1, 1, 1));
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
    c.set_zoom(0.0);
    c.set_focus(DVec2::new(32.0, 32.0));
    c
}

/// Everything the scene pass draws except skinned units, at the camera over the map's middle.
fn fill_scene(r: &mut Renderer, map: &Map, w: u32, h: u32) {
    use sf_data::terrain::TerrainTypes;
    use sf_render::cell_overlay::{CellLayer, CellOverlayStyle};
    r.set_terrain(map);
    let types = TerrainTypes::embedded();
    let palette = CellOverlayStyle::embedded().palette(&types).unwrap();
    let layer = map.terrain().expect("test64 has a terrain layer");
    r.set_cell_layer(CellLayer::new(
        layer.width(),
        layer.height(),
        layer.ids().to_vec(),
        |_| false,
        palette,
    ));
    r.set_debug_view(DebugView {
        cells: true,
        ..DebugView::default()
    });
    r.set_view_proj(map_camera(map, w, h).view_proj());
    let at = |x: f32, z: f32| Mat4::from_translation(Vec3::new(x, map.height_at(x, z) + 1.0, z));
    let cube = |x: f32, z: f32| Instance {
        model: at(x, z).to_cols_array_2d(),
        color: [0.8, 0.3, 0.2, 1.0],
    };
    r.set_instances(
        sf_render::scene::MeshKind::Cube,
        &[cube(30.0, 30.0), cube(34.0, 33.0)],
    );
    r.set_effects(&[EffectInstance {
        position: [32.0, map.height_at(32.0, 32.0) + 2.0, 32.0],
        size_px: 24.0,
        color: [0.6, 0.4, 0.1, 0.0],
    }]);
    r.set_shadows(&[ShadowInstance {
        centre: [32.0, map.height_at(32.0, 32.0) + 0.05, 32.0, 0.6],
        shape: [1.5, 1.0, 0.3, 0.5],
        ground: [0.0; 4],
        colour: [0.0; 4],
    }]);
}

fn assert_all_drawn(r: &Renderer) {
    let s = r.draw_stats();
    assert!(s.terrain_draw_calls > 0, "terrain: {s:?}");
    assert!(s.cell_overlay_draw_calls > 0, "cell grid: {s:?}");
    assert!(s.dynamic_draw_calls > 0, "units: {s:?}");
    assert!(s.effect_draw_calls > 0, "particles: {s:?}");
    assert!(s.shadow_draw_calls > 0, "contact shadows: {s:?}");
}

#[test]
fn a_full_frame_is_accepted_at_four_samples() {
    let map = test_map();
    let mut r = renderer();
    fill_scene(&mut r, &map, SIZE, SIZE);
    let one = render_checked(&mut r);
    assert_all_drawn(&r);

    // Switching on rebuilds the pipelines of everything already made.
    r.set_msaa(4);
    let four = render_checked(&mut r);
    assert_all_drawn(&r);
    let diff = compare(&one, &four, 40).unwrap();
    assert!(
        diff.ratio() < 0.10,
        "4x is the same picture as 1x with softer edges, not another one: {} of {} pixels",
        diff.differing,
        diff.total
    );

    // A terrain and a cell layer made while on use the count too.
    fill_scene(&mut r, &map, SIZE, SIZE);
    render_checked(&mut r);
    assert_all_drawn(&r);

    // Off again: back to the picture of 1x, bit for bit.
    r.set_msaa(1);
    let back = render_checked(&mut r);
    assert!(one.pixels == back.pixels);
}

#[test]
fn a_resize_keeps_the_targets_in_step_at_four_samples() {
    let map = test_map();
    let mut r = renderer();
    r.set_msaa(4);
    fill_scene(&mut r, &map, SIZE, SIZE);
    render_checked(&mut r);
    r.resize(200, 120);
    r.set_view_proj(map_camera(&map, 200, 120).view_proj());
    let img = render_checked(&mut r);
    assert_eq!((img.width, img.height), (200, 120));
    assert_all_drawn(&r);
}

#[test]
fn skinned_units_are_drawn_at_four_samples_too() {
    let mut r = renderer_of(128, 128);
    r.set_scene(&[]);
    r.set_background([0, 0, 0]);
    let model = load_glb(
        &skinned_writer::write(&skinned_writer::bar([0.9, 0.6, 0.1])),
        &AxisConvention::ENGINE,
    )
    .expect("the bar loads");
    let set = glb::model_set(std::slice::from_ref(&model), &glb::DEFAULT_SWITCH_PX).unwrap();
    r.set_model_meshes(set.extra_meshes());
    let view = glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 0.0, 10.0), Vec3::ZERO, Vec3::Y);
    let proj = glam::camera::rh::proj::directx::orthographic(-2.0, 3.0, -1.5, 3.5, 0.1, 20.0);
    r.set_view_proj(proj * view);
    r.set_mesh_instances(
        MeshId(BUILTIN_MESHES as u16),
        &[Instance {
            model: Mat4::IDENTITY.to_cols_array_2d(),
            color: [1.0; 4],
        }],
    );
    let one = render_checked(&mut r);
    assert_eq!(r.draw_stats().skinned_draw_calls, 1);
    r.set_msaa(4);
    let four = render_checked(&mut r);
    assert_eq!(r.draw_stats().skinned_draw_calls, 1);
    let lit = |img: &Rgba8| {
        (0..128u32)
            .flat_map(|y| (0..128u32).map(move |x| (x, y)))
            .filter(|&(x, y)| img.pixel(x, y)[..3].iter().any(|&c| c > 20))
            .count()
    };
    let (a, b) = (lit(&one), lit(&four));
    // The in-between pixels of the edges count as lit once they are blended, so 4x has a few more.
    assert!(
        a > 200 && b >= a && b < a + a / 3,
        "{a} lit pixels at 1x, {b} at 4x"
    );
}

#[test]
fn four_samples_smooth_the_edges_and_match_the_golden() {
    let mut r = renderer();
    let one = r.render_to_image().unwrap();
    r.set_msaa(4);
    let four = r.render_to_image().unwrap();
    let (c1, c4) = (distinct_colours(&one), distinct_colours(&four));
    println!("distinct colours: {c1} at 1x, {c4} at 4x");
    assert!(
        c4 > c1 + c1 / 10,
        "the silhouettes gain in-between colours: {c1} -> {c4}"
    );
    // The same picture otherwise: a skipped resolve leaves the HDR target at the clear colour.
    let diff = compare(&one, &four, 40).unwrap();
    assert!(diff.ratio() < 0.06, "{} of {}", diff.differing, diff.total);

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/msaa4_256.png");
    if std::env::var_os("SF_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        image::write_png(&path, &four).expect("write golden");
        return;
    }
    let golden = image::read_png(&path).expect("golden (SF_UPDATE_GOLDEN=1 makes it)");
    let diff = compare(&four, &golden, TOLERANCE.channel).expect("same size");
    println!(
        "golden diff: {} of {} pixels, max channel {}",
        diff.differing, diff.total, diff.max_channel
    );
    assert!(diff.within(TOLERANCE));
}

/// The memory the setting costs at 1080p, written out so a change of format or count is seen: the HDR
/// target (`Rgba16Float`, 8 bytes a pixel), the multisampled colour target (8 bytes a sample) and the
/// depth buffer (`Depth32Float`, 4 bytes a sample).
#[test]
fn the_scene_targets_take_the_memory_written_down() {
    let mut r = renderer_of(1920, 1080);
    let px = 1920 * 1080;
    assert_eq!(r.scene_target_bytes(), px * (8 + 4), "off: 24,883,200");
    r.set_msaa(4);
    assert_eq!(
        r.scene_target_bytes(),
        px * (8 + 8 * 4 + 4 * 4),
        "4x: 116,121,600"
    );
}
