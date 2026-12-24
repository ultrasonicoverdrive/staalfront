//! Debug gizmo lines on the GPU (WP1.18, `docs/rules/debug_gizmos.md`).
//!
//! Never two `Renderer::headless` instances alive at once on this thread: on some software and
//! hardware adapters alike, two live devices at a time can stall. Every test keeps exactly one
//! `Renderer`, rendering the base picture (no gizmos) before `set_gizmos` adds the line.

use glam::{Mat4, Vec2, Vec3};
use sf_data::haze_look::HazeLook;
use sf_data::light_look::LightLook;
use sf_render::gizmo::GizmoLine;
use sf_render::image::Rgba8;
use sf_render::scene::{MeshKind, PlaceholderCamera, SceneObject};
use sf_render::{GpuOptions, Renderer};

const SIZE: u32 = 64;

fn renderer_of() -> Renderer {
    let mut r = Renderer::headless(SIZE, SIZE, &GpuOptions::software())
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(SIZE, SIZE, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_background([10, 10, 10]);
    r.set_scene(&[ground()]);
    r.set_view_proj(view());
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

fn ground() -> SceneObject {
    SceneObject {
        mesh: MeshKind::Plane,
        transform: Mat4::from_scale(Vec3::new(200.0, 1.0, 200.0)),
        color: [0.2, 0.3, 0.1],
    }
}

/// Straight overhead view of the origin: pixel rows are world `z`, columns world `x`.
fn view() -> Mat4 {
    PlaceholderCamera {
        eye: Vec3::new(0.0, 20.0, 0.001),
        target: Vec3::ZERO,
        fov_y_radians: 45_f32.to_radians(),
    }
    .view_proj(1.0)
}

fn line_at(y: f32) -> GizmoLine {
    GizmoLine {
        a: [-15.0, y, 0.0, 0.0],
        b: [15.0, y, 0.0, 0.0],
        colour: [1.0, 1.0, 1.0, 1.0],
    }
}

/// The pixel row the world line (at `z = 0`) projects to.
fn line_row() -> u32 {
    let c = view() * Vec3::ZERO.extend(1.0);
    ((0.5 - c.y / c.w * 0.5) * SIZE as f32) as u32
}

fn differing_columns(base: &Rgba8, line: &Rgba8, row: u32) -> usize {
    (0..SIZE)
        .filter(|&x| base.pixel(x, row) != line.pixel(x, row))
        .count()
}

/// Rows adjacent to `row`, within the picture (software rasterisers place a one-pixel line a row off
/// now and then, R1 of the build plan).
fn far_rows(row: u32) -> [u32; 2] {
    [row.saturating_sub(4), (row + 4).min(SIZE - 1)]
}

/// Columns that differ anywhere in `row - 1..=row + 1` (R1: some adapters place a one-pixel line a
/// row off; the row the line is meant for still must not be relied on exactly).
fn differing_near_row(base: &Rgba8, other: &Rgba8, row: u32) -> usize {
    (row.saturating_sub(1)..=(row + 1).min(SIZE - 1))
        .map(|y| differing_columns(base, other, y))
        .max()
        .unwrap_or(0)
}

#[test]
fn a_line_lands_on_its_pixels_at_1x_and_4x() {
    let row = line_row();
    for msaa in [1, 4] {
        let mut r = renderer_of();
        if msaa > 1 {
            assert_eq!(r.set_msaa(msaa), msaa, "MSAA {msaa} is supported");
        }
        let base_img = render_checked(&mut r);
        r.set_gizmos(&[line_at(0.2)], 0.0005);
        let on_img = render_checked(&mut r);
        // A software rasteriser may place the one-pixel line a row off (R1); any of row-1..=row+1
        // must show it clearly.
        let changed = differing_near_row(&base_img, &on_img, row);
        assert!(
            changed * 10 >= SIZE as usize * 9,
            "MSAA {msaa}: only {changed}/{SIZE} columns near row {row} differ"
        );
        for far in far_rows(row) {
            assert_eq!(
                differing_columns(&base_img, &on_img, far),
                0,
                "MSAA {msaa}: row {far} should be untouched"
            );
        }
        // Back to 1x and still drawn (`set_msaa` must rebuild the gizmo pipeline, not drop it).
        if msaa > 1 {
            assert_eq!(r.set_msaa(1), 1);
            let back = render_checked(&mut r);
            assert!(
                differing_near_row(&base_img, &back, row) > 0,
                "still drawn at 1x again"
            );
        }
    }
}

#[test]
fn a_line_under_the_ground_is_hidden() {
    let mut r = renderer_of();
    let base_img = render_checked(&mut r);
    // Under the ground plane (y = 0): the depth test (LessEqual against the real depth) hides it.
    r.set_gizmos(&[line_at(-5.0)], 0.0005);
    let under_img = render_checked(&mut r);
    assert!(
        base_img.pixels == under_img.pixels,
        "a line under the ground must not be seen"
    );
}

#[test]
fn an_empty_buffer_draws_nothing() {
    let mut r = renderer_of();
    let base_img = render_checked(&mut r);
    let row = line_row();
    r.set_gizmos(&[line_at(0.2)], 0.0005);
    assert!(differing_near_row(&base_img, &render_checked(&mut r), row) > 0);
    r.set_gizmos(&[], 0.0005);
    let cleared = render_checked(&mut r);
    assert!(
        base_img.pixels == cleared.pixels,
        "an empty buffer draws nothing"
    );
    assert_eq!(r.draw_stats().gizmo_draw_calls, 0);
}

fn lin(byte: u8) -> f32 {
    let c = f32::from(byte) / 255.0;
    if c <= 0.040_45 {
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

/// The line draws into the haze mask only if it were an ordinary mesh: left untouched
/// (`haze_mask::untouched_target()`), its own pixels are hazed exactly like any other geometry at
/// that depth and distance, never treated as a haze-free "clear island" the way a unit's contact
/// shadow is. This pins that by computing the CPU copy of the haze blend at the line's own world
/// point and comparing it to the rendered pixel (within 2/255, as `haze_gpu.rs` does); a mask wrongly
/// written there would show as less haze (closer to the line's raw white) than the formula predicts.
#[test]
fn a_line_leaves_the_haze_mask_alone() {
    let mut r = renderer_of();
    let focus = 10.0_f32;
    r.set_focus_distance(Some(focus));
    let look = HazeLook::test_look();
    let colours = LightLook::embedded().preset("day").unwrap().haze;
    r.set_haze_light(colours);
    // A gizmo-free picture first (haze off), to find the line's own pixel below: at the computed
    // row the one-pixel line can land a row off (R1), and comparing a ground pixel by mistake would
    // make this test pass whatever the mask does.
    let base = render_checked(&mut r);
    let line_y = 0.2_f32;
    r.set_gizmos(&[line_at(line_y)], 0.0005);
    let raw = render_checked(&mut r);
    r.set_haze(Some(look)).unwrap();
    let hazed = render_checked(&mut r);

    let vp = view();
    let world = Vec3::new(0.0, line_y, 0.0);
    let c = vp * world.extend(1.0);
    let px = ((c.x / c.w * 0.5 + 0.5) * SIZE as f32) as u32;
    let py = ((0.5 - c.y / c.w * 0.5) * SIZE as f32) as u32;
    let ly = (py.saturating_sub(1)..=(py + 1).min(SIZE - 1))
        .find(|&y| raw.pixel(px, y) != base.pixel(px, y))
        .unwrap_or_else(|| panic!("no line pixel found near column {px}, row {py}"));
    let eye = sf_render::surface::eye_from_view_proj(vp);
    let dist = (world - eye).length();
    let h = sf_render::haze::amount(&look, dist, focus, world.y);
    assert!(h > 0.05, "the line's own point must sit in real haze: {h}");
    let view_h = Vec2::new(world.x, world.z) - Vec2::new(eye.x, eye.z);
    let sun_h = sf_render::haze::sun_horizontal(Vec3::new(0.5, -0.8, 0.4));
    let hc = sf_render::haze::colour(&look, &colours, view_h.normalize_or_zero(), sun_h, h);
    let expect = sf_render::haze::blend(rgb_lin(&raw, px, ly), hc, h);
    let got = hazed.pixel(px, ly);
    let worst = [expect.x, expect.y, expect.z]
        .into_iter()
        .enumerate()
        .map(|(ch, e)| (srgb(e) - f32::from(got[ch])).abs())
        .fold(0.0, f32::max);
    assert!(
        worst <= 2.0,
        "the line's own pixel must be hazed like any mesh, not a clear island: {worst}/255"
    );
}
