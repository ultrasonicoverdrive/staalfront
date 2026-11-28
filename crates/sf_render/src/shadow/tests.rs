//! The contact shadow (WP11.7a), CPU side: the rule that makes an instance, and the instancer's use of
//! it (centre under the unit, size from the bounds, orientation, none for structures, off, slope, the
//! cross-fade, culling). The pixels and the one draw call are in `tests/shadow_screenshot.rs`; the
//! fog in `sf_game` (`fog_view/tests.rs`).

use super::*;
use crate::camera::{Camera, CameraConfig, DVec2};
use crate::frustum::Frustum;
use crate::icons::Blend;
use crate::instancing::{FrameView, Instancer, Motion};
use crate::pick::UnitId;
use crate::style::Style;
use sf_data::shadow_look::ShadowLook;
use sf_math::render_bridge::metres_to_cells;
use sf_math::{Facing, Vec2};

const FRAC_TURN: f32 = std::f32::consts::TAU / 256.0;

fn look() -> ShadowLook {
    ShadowLook::embedded()
}

fn cells(x: f32, z: f32) -> Vec2 {
    Vec2::new(metres_to_cells(x), metres_to_cells(z))
}

/// A unit standing still at `(x, z)` facing `facing` steps.
fn unit(shape: u8, id: u32, at: (f32, f32), facing: u8) -> Motion {
    Motion::from_fixed(
        shape,
        0,
        cells(at.0, at.1),
        cells(at.0, at.1),
        Facing::new(facing),
        Facing::new(facing),
    )
    .with_id(UnitId::from_parts(id, 0))
}

/// Shape 0 is a 4 m long, 2 m wide box: a vehicle's footprint.
fn style() -> Style {
    Style::from_ron(
        "(palette: [(name: \"a\", srgb: (200, 30, 30))],
          shapes: [(mesh: Cube, size: (4.0, 1.0, 2.0)), (mesh: Cube, size: (0.25, 1.8, 0.25))])",
    )
    .unwrap()
}

fn camera() -> Camera {
    let cfg = CameraConfig {
        map_size: DVec2::new(256.0, 256.0),
        ..CameraConfig::default()
    };
    let mut c = Camera::new(cfg, 1280, 720);
    c.set_zoom(0.5);
    c.set_focus(DVec2::new(128.0, 128.0));
    c
}

/// Build one frame of `motions` the way the game does (flat ground at `height`).
fn frame(
    motions: &[Motion],
    scale: f32,
    blend: Blend,
    ground: impl Fn(f32, f32) -> f32,
    configure: impl FnOnce(&mut Instancer),
) -> Instancer {
    let mut inst = Instancer::new(style(), (256.0, 256.0));
    inst.set_height_range(0.0, 30.0);
    configure(&mut inst);
    inst.update_tick(motions.iter().copied());
    let frustum = Frustum::from_view_proj(camera().view_proj());
    let view = FrameView::models_only(&frustum, 0.0).with_model_scale(scale);
    let view = FrameView { blend, ..view };
    inst.build_frame(&view, ground);
    inst
}

/// Two lists of numbers are the same to a millionth (the factors are not exact in f32).
fn near(got: &[f32], want: &[f32]) {
    assert_eq!(got.len(), want.len());
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < 1e-5, "{got:?} vs {want:?}");
    }
}

fn flat(height: f32) -> impl Fn(f32, f32) -> f32 {
    move |_, _| height
}

fn one(inst: &Instancer) -> ShadowInstance {
    assert_eq!(inst.shadow_instances().len(), 1);
    inst.shadow_instances()[0]
}

#[test]
fn a_shadow_instance_is_four_vec4() {
    // The shader reads four vec4 per instance (`shadow.wgsl`): the stride is part of the contract.
    assert_eq!(std::mem::size_of::<ShadowInstance>(), 64);
    assert_eq!(std::mem::align_of::<ShadowInstance>(), 4);
}

#[test]
fn the_class_numbers_come_from_the_look_and_the_footprint() {
    // Footprint 4 x 2 m, vehicle size 1.9: radii 3.8 and 1.9.
    let l = look();
    near(
        &half_extents(&l, ShadowClass::Vehicle, [4.0, 2.0]),
        &[3.8, 1.9],
    );
    // Infantry 0.8 x 0.5, size 2.2: 0.88 along, 0.55 across.
    near(
        &half_extents(&l, ShadowClass::Infantry, [0.8, 0.5]),
        &[0.88, 0.55],
    );
    // A footprint smaller than the least radius gets the least radius.
    assert_eq!(
        half_extents(&l, ShadowClass::Infantry, [0.1, 0.1]),
        [0.3, 0.3]
    );
    // A vessel 10 x 3, size 1.7.
    near(
        &half_extents(&l, ShadowClass::Vessel, [10.0, 3.0]),
        &[8.5, 2.55],
    );
}

#[test]
fn the_instance_carries_the_looks_numbers() {
    let l = look();
    let spec = ShadowSpec {
        class: ShadowClass::Vehicle,
        centre: [10.0, 2.0, 20.0],
        steps: 64.0,
        footprint: [4.0, 2.0],
        corners: [2.0, 2.5, 2.0, 1.5],
        weight: 1.0,
    };
    let s = make(&l, &spec).unwrap();
    near(&s.centre, &[10.0, 2.04, 20.0, 0.70]);
    near(&s.shape[..2], &[3.8, 1.9]);
    assert!((s.shape[2] - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
    assert_eq!(s.shape[3], 0.50);
    // The corners are the terrain height there relative to the ground at the centre (mean 0: not raised).
    assert_eq!(s.ground, [0.0, 0.5, 0.0, -0.5]);
    // The colour is the linear light of (12, 12, 6).
    let lin = rgb_to_linear((12, 12, 6));
    assert_eq!(s.colour[..3], lin);
    // The cross-fade weight scales the opacity and nothing else.
    let half = make(
        &l,
        &ShadowSpec {
            weight: 0.5,
            ..spec
        },
    )
    .unwrap();
    assert!((half.centre[3] - 0.35).abs() < 1e-6);
    assert_eq!(half.shape, s.shape);
    // A faded-out model and the switch both give none.
    assert!(
        make(
            &l,
            &ShadowSpec {
                weight: 0.0,
                ..spec
            }
        )
        .is_none()
    );
    let off = ShadowLook {
        enabled: false,
        ..l
    };
    assert!(make(&off, &spec).is_none());
    // A cliff does not stand the decal up like a wall (at most 45 degrees at the corner's distance
    // from the centre, here 4.25 m); a NaN is flat.
    let steep = make(
        &l,
        &ShadowSpec {
            corners: [100.0, f32::NAN, 2.0, 2.0],
            ..spec
        },
    )
    .unwrap();
    let reach = 3.8_f32.hypot(1.9) * MAX_SLOPE;
    assert_eq!(steep.ground, [reach, 0.0, 0.0, 0.0]);
    // A hill under the unit (the corners lie below the ground at the centre) lifts the whole decal by
    // the difference of their mean, so the middle is not buried.
    let hill = make(
        &l,
        &ShadowSpec {
            corners: [1.0, 1.0, 1.0, 1.0],
            ..spec
        },
    )
    .unwrap();
    assert_eq!(hill.ground, [0.0; 4]);
    let dip = make(
        &l,
        &ShadowSpec {
            corners: [1.0, 1.0, 3.0, 3.0],
            ..spec
        },
    )
    .unwrap();
    // Offsets -1, -1, +1, +1 have mean 0: kept as they are.
    assert_eq!(dip.ground, [-1.0, -1.0, 1.0, 1.0]);
}

#[test]
fn the_shadow_is_centred_under_the_unit_on_the_ground_there() {
    let inst = frame(
        &[unit(0, 0, (120.0, 130.0), 0)],
        1.0,
        Blend::MODELS,
        flat(2.0),
        |_| {},
    );
    let s = one(&inst);
    assert_eq!(s.centre[0], 120.0);
    assert_eq!(s.centre[2], 130.0);
    assert!(
        (s.centre[1] - (2.0 + look().lift)).abs() < 1e-6,
        "{:?}",
        s.centre
    );
    assert_eq!(inst.stats().shadows, 1);
}

#[test]
fn the_size_follows_the_bounds_the_class_and_the_model_scale() {
    // Shape 0 is 4 x 2 m: vehicle radii 3.8 x 1.9.
    let inst = frame(
        &[unit(0, 0, (120.0, 130.0), 0)],
        1.0,
        Blend::MODELS,
        flat(0.0),
        |_| {},
    );
    near(&one(&inst).shape[..2], &[3.8, 1.9]);
    // The same footprint as infantry: size 2.2 instead of 1.9.
    let man = unit(0, 0, (120.0, 130.0), 0).with_shadow_class(ShadowClass::Infantry);
    let inst = frame(&[man], 1.0, Blend::MODELS, flat(0.0), |_| {});
    near(&one(&inst).shape[..2], &[4.4, 2.2]);
    // A model drawn twice as large (far-zoom readability scale) has a shadow twice as large.
    let inst = frame(
        &[unit(0, 0, (120.0, 130.0), 0)],
        2.0,
        Blend::MODELS,
        flat(0.0),
        |_| {},
    );
    near(&one(&inst).shape[..2], &[7.6, 3.8]);
    // A small shape (0.25 x 0.25) gets at least the least radius.
    let inst = frame(
        &[unit(1, 0, (120.0, 130.0), 0)],
        1.0,
        Blend::MODELS,
        flat(0.0),
        |_| {},
    );
    near(&one(&inst).shape[..2], &[0.3, 0.3]);
}

#[test]
fn the_ellipse_turns_with_the_facing() {
    for facing in [0_u8, 32, 64, 128, 200] {
        let inst = frame(
            &[unit(0, 0, (120.0, 130.0), facing)],
            1.0,
            Blend::MODELS,
            flat(0.0),
            |_| {},
        );
        let want = f32::from(facing) * FRAC_TURN;
        assert!((one(&inst).shape[2] - want).abs() < 1e-5, "facing {facing}");
    }
}

#[test]
fn a_structure_has_no_shadow_and_a_unit_next_to_it_has() {
    let motions = [
        unit(0, 0, (120.0, 130.0), 0).with_structure(true),
        unit(0, 1, (126.0, 130.0), 0),
    ];
    let inst = frame(&motions, 1.0, Blend::MODELS, flat(0.0), |_| {});
    assert_eq!(inst.stats().models, 2);
    let s = one(&inst);
    assert_eq!(s.centre[0], 126.0);
}

#[test]
fn off_in_the_look_builds_none() {
    let inst = frame(
        &[unit(0, 0, (120.0, 130.0), 0)],
        1.0,
        Blend::MODELS,
        flat(0.0),
        |i| {
            i.set_shadow_look(ShadowLook {
                enabled: false,
                ..look()
            })
        },
    );
    assert!(inst.shadow_instances().is_empty());
    assert_eq!(inst.stats().shadows, 0);
    assert_eq!(inst.stats().models, 1);
}

#[test]
fn the_corners_of_the_decal_are_on_the_terrain_under_them() {
    // A hillside rising half a metre per metre towards +x, none towards +z. The vehicle's ellipse has radii
    // 3.8 along x and 1.9 across: its corners are at x = 116.2 (the first and last) and 123.8 (the others).
    let inst = frame(
        &[unit(0, 0, (120.0, 130.0), 0)],
        1.0,
        Blend::MODELS,
        |x, _| 0.5 * x,
        |_| {},
    );
    let s = one(&inst);
    let want = [-1.9, 1.9, 1.9, -1.9];
    for (g, w) in s.ground.iter().zip(want) {
        assert!((g - w).abs() < 1e-3, "{:?}", s.ground);
    }
    // It is centred on the ground at the centre, not at some other height.
    assert!(
        (s.centre[1] - (60.0 + look().lift)).abs() < 1e-3,
        "{:?}",
        s.centre
    );
}

#[test]
fn a_unit_drawn_only_as_an_icon_or_outside_the_view_has_none() {
    // Icons only: no model, so no shadow.
    let inst = frame(
        &[unit(0, 0, (120.0, 130.0), 0)],
        1.0,
        Blend::ICONS,
        flat(0.0),
        |_| {},
    );
    assert_eq!(inst.stats().models, 0);
    assert!(inst.shadow_instances().is_empty());
    // Far outside the camera's view: its tile is culled, so no shadow is made.
    let far = unit(0, 1, (10.0, 10.0), 0);
    let near = unit(0, 2, (128.0, 128.0), 0);
    let mut cam = camera();
    cam.set_zoom(0.05);
    let mut inst = Instancer::new(style(), (256.0, 256.0));
    inst.set_height_range(0.0, 30.0);
    inst.update_tick([far, near]);
    let frustum = Frustum::from_view_proj(cam.view_proj());
    inst.build_frame(&FrameView::models_only(&frustum, 0.0), flat(0.0));
    assert_eq!(inst.stats().visible, 1, "the far unit is culled");
    assert_eq!(inst.shadow_instances().len(), 1);
    assert_eq!(inst.shadow_instances()[0].centre[0], 128.0);
}

#[test]
fn one_shadow_per_model_drawn() {
    let motions: Vec<_> = (0..50)
        .map(|i| {
            unit(
                0,
                i,
                (100.0 + (i % 10) as f32 * 5.0, 100.0 + (i / 10) as f32 * 5.0),
                0,
            )
        })
        .collect();
    let inst = frame(&motions, 1.0, Blend::MODELS, flat(0.0), |_| {});
    assert_eq!(inst.shadow_instances().len(), 50);
    assert_eq!(inst.stats().shadows, inst.stats().models);
}
