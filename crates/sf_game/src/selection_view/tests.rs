//! The selection feedback without a GPU: the ring geometry, and what gets
//! drawn on the world layer for what is selected. The picture itself is
//! checked by `tests/selection_screenshot.rs`.

use super::*;
use crate::sim_snapshot::SimSnapshot;
use sf_data::units::UnitDefs;
use sf_math::Vec2;
use sf_render::camera::{Camera, CameraConfig, DVec2};
use sf_render::{FrameView, Frustum, Motion, Style};
use sf_sim::{Cell, Command, Kind, PlayerId, UnitClass, World, WorldConfig};
use sf_ui::{Ui, UiConfig, UiInput};

const W: f32 = 960.0;
const H: f32 = 540.0;

fn camera(zoom: f64, focus: (f64, f64)) -> Camera {
    let cfg = CameraConfig {
        map_size: DVec2::new(256.0, 256.0),
        ..CameraConfig::default()
    };
    let mut c = Camera::new(cfg, W as u32, H as u32);
    c.set_zoom(zoom);
    c.set_focus(DVec2::new(focus.0, focus.1));
    c
}

fn bounds(points: &[[f32; 2]]) -> ([f32; 2], [f32; 2]) {
    points
        .iter()
        .fold(([f32::MAX; 2], [f32::MIN; 2]), |(lo, hi), p| {
            (
                [lo[0].min(p[0]), lo[1].min(p[1])],
                [hi[0].max(p[0]), hi[1].max(p[1])],
            )
        })
}

#[test]
fn a_circle_on_the_ground_projects_to_a_loop_round_its_centre() {
    let cam = camera(0.2, (128.0, 128.0));
    let vp = cam.view_proj();
    let centre = Vec3::new(128.0, 0.0, 128.0);
    let mut out = Vec::new();
    assert!(ground_loop(
        &vp,
        [W, H],
        centre,
        0.0,
        GroundShape::Circle(2.0),
        &mut out
    ));
    assert_eq!(out.len(), RING_POINTS);
    let (lo, hi) = bounds(&out);
    let (c, _) = project_px(&vp, centre, [W, H]).unwrap();
    assert!(lo[0] < c[0] && c[0] < hi[0] && lo[1] < c[1] && c[1] < hi[1]);
    // The ground is seen at a slant: a circle is wider than it is high.
    assert!(hi[0] - lo[0] > hi[1] - lo[1]);
    // A bigger ring is bigger on the screen; the buffer is reused, not grown.
    let capacity = out.capacity();
    assert!(ground_loop(
        &vp,
        [W, H],
        centre,
        0.0,
        GroundShape::Circle(4.0),
        &mut out
    ));
    let (lo2, hi2) = bounds(&out);
    assert!(hi2[0] - lo2[0] > 1.8 * (hi[0] - lo[0]));
    assert_eq!(out.len(), RING_POINTS, "cleared before each loop");
    assert_eq!(out.capacity(), capacity);
}

#[test]
fn a_box_outline_has_four_corners_that_turn_with_the_facing() {
    let cam = camera(0.2, (128.0, 128.0));
    let vp = cam.view_proj();
    let centre = Vec3::new(128.0, 0.0, 128.0);
    let shape = GroundShape::Rect {
        along: 8.0,
        across: 2.0,
    };
    let (mut flat, mut turned) = (Vec::new(), Vec::new());
    assert!(ground_loop(&vp, [W, H], centre, 0.0, shape, &mut flat));
    assert!(ground_loop(&vp, [W, H], centre, 64.0, shape, &mut turned));
    assert_eq!((flat.len(), turned.len()), (4, 4));
    let (lo, hi) = bounds(&flat);
    let (tlo, thi) = bounds(&turned);
    // Along the facing is x at facing 0, so it is the wide way; a quarter turn
    // puts the long side along z, which is the deep way.
    assert!(hi[0] - lo[0] > thi[0] - tlo[0]);
    assert!(thi[1] - tlo[1] > hi[1] - lo[1]);
}

#[test]
fn a_ring_behind_the_camera_is_not_drawn() {
    let cam = camera(0.2, (128.0, 128.0));
    let eye = cam.eye();
    let behind = Vec3::new(eye.x as f32, eye.y as f32 + 50.0, eye.z as f32 + 300.0);
    let mut out = Vec::new();
    assert!(!ground_loop(
        &cam.view_proj(),
        [W, H],
        behind,
        0.0,
        GroundShape::Circle(2.0),
        &mut out
    ));
}

/// Quads of one ring: a quarter each.
const RING: usize = 4;
/// Quads of a bar: its edge, its bed and its fill.
const BAR: usize = 3;

#[test]
fn marks_are_sized_from_the_model_and_a_structure_gets_a_box() {
    let size = [3.0, 2.0, 5.0];
    let radius = |category| match mark_shape(category, size) {
        GroundShape::Circle(r) => r,
        shape => panic!("a circle, not {shape:?}"),
    };
    // From the longer side: a vehicle's ring is a fifth wider than it, a man's a tenth narrower.
    for (category, want) in [
        (Some(Category::Vehicle), 3.0),
        (Some(Category::Vessel), 3.0),
        (None, 3.0),
        (Some(Category::Infantry), 2.25),
    ] {
        let got = radius(category);
        assert!((got - want).abs() < 1e-5, "{category:?}: {got}");
    }
    let structure = mark_shape(Some(Category::Structure), size);
    let (along, across) = (4.2, 6.2);
    assert_eq!(structure, GroundShape::Rect { along, across });
}

#[test]
fn the_health_bar_goes_green_amber_red() {
    let (g, a, r) = (health_color(1.0), health_color(0.5), health_color(0.1));
    assert!(g.1 > g.0 && a.0 > 200 && a.1 > 150 && r.0 > 200 && r.1 < 100);
    assert_eq!(health_color(0.61), g);
    assert_eq!(health_color(0.6), a);
    assert_eq!(health_color(0.3), r);
}

/// A world with a tank and a barracks of the local player, an enemy tank and
/// a neutral ore field, and an instancer that has drawn a frame of them.
struct Frame {
    world: World,
    instancer: Instancer,
    geometry: FrameGeometry,
    ids: Vec<EntityId>,
}

impl Frame {
    /// The world as the presentation reads it.
    fn snap(&self) -> SimSnapshot {
        SimSnapshot::capture(&self.world)
    }
}

fn frame(zoom: f64, blend: Blend) -> Frame {
    frame_scaled(zoom, blend, 1.0)
}

/// [`frame`] with the models drawn `scale` times their size (the far-zoom scale of `camera.ron`).
fn frame_scaled(zoom: f64, blend: Blend, scale: f32) -> Frame {
    let defs = UnitDefs::embedded();
    let table = sf_bridge::unit_table(&defs).unwrap();
    let mut world = World::new(WorldConfig::new(2).with_map_size(64, 64))
        .unwrap()
        .with_units(table)
        .unwrap();
    let kind = |role: &str| Kind(defs.kind_of(role).unwrap());
    let schedule = |world: &mut World, owner: u8, command| {
        world
            .schedule(world.tick(), PlayerId(owner), command)
            .unwrap();
    };
    schedule(
        &mut world,
        0,
        Command::SpawnUnit {
            kind: kind("light_tank"),
            pos: Vec2::from_ints(32, 32),
            owner: PlayerId(0),
        },
    );
    schedule(
        &mut world,
        0,
        Command::PlaceStructure {
            kind: kind("barracks"),
            cell: Cell::new(36, 30),
            owner: PlayerId(0),
        },
    );
    schedule(
        &mut world,
        1,
        Command::SpawnUnit {
            kind: kind("light_tank"),
            pos: Vec2::from_ints(28, 32),
            owner: PlayerId(1),
        },
    );
    schedule(
        &mut world,
        2,
        Command::SpawnUnit {
            kind: kind("ore_field"),
            pos: Vec2::from_ints(32, 28),
            owner: PlayerId(2),
        },
    );
    world.step();
    let views: Vec<_> = world.snapshot().iter().collect();
    let ids = views.iter().map(|v| v.id).collect();
    let mut instancer = Instancer::new(Style::embedded().scaled(3.0), (256.0, 256.0));
    instancer.set_height_range(0.0, 1.0);
    instancer.update_tick(views.iter().map(|v| {
        Motion::from_fixed(
            (v.kind.0 % 3) as u16,
            v.owner.0,
            v.prev_pos,
            v.pos,
            v.prev_facing,
            v.facing,
        )
        .with_id(UnitId::from_parts(v.id.index(), v.id.generation()))
    }));
    let cam = camera(zoom, (128.0, 128.0));
    let vp = cam.view_proj();
    let frustum = Frustum::from_view_proj(vp);
    let eye = sf_render::EyeView::from_view_proj(vp, H);
    instancer.build_frame(
        &FrameView::new(&frustum, 0.0, eye, blend, 1.0).with_model_scale(scale),
        |_, _| 0.0,
    );
    let geometry = FrameGeometry {
        view_proj: vp,
        viewport: [W, H],
        ui_scale: 1.0,
        blend,
        icon_px: instancer.icon_params().size_px,
    };
    Frame {
        world,
        instancer,
        geometry,
        ids,
    }
}

fn quads_for(frame: &mut Frame, selection: &Selection) -> usize {
    let snap = frame.snap();
    quads_of(frame, selection, &snap, None)
}

/// The quads drawn for `selection` in `snap` with the pointer on `pointed_at`.
fn quads_of(
    frame: &mut Frame,
    selection: &Selection,
    snap: &SimSnapshot,
    pointed_at: Option<EntityId>,
) -> usize {
    let mut ui = Ui::new(UiConfig::default());
    assert!(ui.set_rings(&ring_look()));
    ui.begin_frame(UiInput::default(), (W as u32, H as u32), 1.0);
    ui.end_frame();
    let mut layer = ui.world_layer();
    let mut view = SelectionView::default();
    view.point_at(pointed_at);
    view.mark(
        &mut frame.instancer,
        selection,
        snap,
        &frame.geometry,
        &mut layer,
    );
    layer.quad_count()
}

fn local() -> Selection {
    Selection::new(crate::commands::LOCAL_PLAYER)
}

#[test]
fn with_nothing_selected_nothing_is_drawn_and_no_icon_is_marked() {
    let mut f = frame(0.2, Blend::from_model_weight(0.5));
    assert_eq!(quads_for(&mut f, &local()), 0);
    assert!(f.instancer.icon_instances().iter().all(|i| !i.selected()));
}

#[test]
fn a_selected_unit_gets_a_ring_a_bar_and_a_selected_icon() {
    let mut f = frame(0.2, Blend::from_model_weight(0.5));
    let mut selection = local();
    selection.drag(&f.snap(), &f.ids, false);
    assert_eq!(selection.len(), 1, "the tank; the barracks is not dragged");
    let quads = quads_for(&mut f, &selection);
    assert_eq!(quads, RING + BAR);
    assert_eq!(
        f.instancer
            .icon_instances()
            .iter()
            .filter(|i| i.selected())
            .count(),
        1
    );
}

/// A man has a bar only while he is hurt or the pointer is on him; a vehicle and a structure always have
/// theirs, whole or not.
#[test]
fn a_man_has_a_bar_when_he_is_hurt_or_pointed_at() {
    let mut f = frame(0.2, Blend::MODELS);
    let defs = UnitDefs::embedded();
    let man = Kind(defs.kind_of("rifleman").unwrap());
    let mut snap = f.snap();
    let tank = f
        .ids
        .iter()
        .copied()
        .find(|&id| facts(&snap, id).is_some_and(|x| x.owner.0 == 0));
    let id = tank.unwrap();
    let mut selection = local();
    selection.click(&snap, Some(id), false);
    // A whole vehicle.
    assert_eq!(quads_of(&mut f, &selection, &snap, None), RING + BAR);
    // The same thing as a man.
    let view = snap.views_mut_for_test().iter_mut().find(|v| v.id == id);
    view.unwrap().kind = man;
    let full = snap.stats_of(id).unwrap().hp;
    snap.set_hp_for_test(id, full);
    assert_eq!(quads_of(&mut f, &selection, &snap, None), RING, "whole");
    let on = quads_of(&mut f, &selection, &snap, Some(id));
    assert_eq!(on, RING + BAR, "pointed at");
    let other = f.ids.iter().copied().find(|&o| o != id);
    assert_eq!(quads_of(&mut f, &selection, &snap, other), RING);
    snap.set_hp_for_test(id, full - 1);
    assert_eq!(
        quads_of(&mut f, &selection, &snap, None),
        RING + BAR,
        "hurt"
    );
    let look = shipped_look();
    assert!(look.infantry.bar.when_needed);
    assert!(!look.vehicle.bar.when_needed && !look.structure.bar.when_needed);
}

#[test]
fn a_structure_gets_four_corners_and_a_bar() {
    let mut f = frame(0.2, Blend::MODELS);
    let barracks = f
        .ids
        .iter()
        .copied()
        .find(|&id| facts(&f.snap(), id).is_some_and(|x| x.class == UnitClass::Structure))
        .unwrap();
    let mut selection = local();
    selection.click(&f.snap(), Some(barracks), false);
    // Four corners of two lines, each a light line over a dark one.
    assert_eq!(quads_for(&mut f, &selection), 4 * 2 * 2 + BAR);
}

#[test]
fn an_inspected_enemy_is_drawn_and_never_joins_the_selection() {
    let mut f = frame(0.2, Blend::MODELS);
    let enemy = f
        .ids
        .iter()
        .copied()
        .find(|&id| f.world.get(id).unwrap().owner.0 == 1)
        .unwrap();
    let mut selection = local();
    selection.click(&f.snap(), Some(enemy), false);
    assert!(selection.is_empty());
    assert_eq!(quads_for(&mut f, &selection), RING + BAR);
}

#[test]
fn an_ore_field_that_cannot_be_damaged_has_a_ring_but_no_bar() {
    let mut f = frame(0.2, Blend::MODELS);
    let crate_id = f
        .ids
        .iter()
        .copied()
        .find(|&id| f.world.get(id).unwrap().owner.0 == 2)
        .unwrap();
    assert_eq!(f.world.stats_of(crate_id).map(|s| s.hp), Some(0));
    let mut selection = local();
    selection.click(&f.snap(), Some(crate_id), false);
    assert_eq!(selection.inspected(), Some(crate_id));
    assert_eq!(quads_for(&mut f, &selection), RING);
}

#[test]
fn zoomed_out_the_ring_is_left_out_and_the_bar_sits_over_the_icon() {
    let mut f = frame(1.0, Blend::ICONS);
    let mut selection = local();
    selection.drag(&f.snap(), &f.ids, false);
    assert_eq!(quads_for(&mut f, &selection), 3, "a bar, no ring");
}

#[test]
fn the_dead_are_not_drawn() {
    let mut f = frame(0.2, Blend::MODELS);
    let mut selection = local();
    selection.drag(&f.snap(), &f.ids, false);
    let tank = selection.ids()[0];
    f.world
        .schedule(
            f.world.tick(),
            crate::commands::LOCAL_PLAYER,
            Command::Despawn { id: tank },
        )
        .unwrap();
    f.world.step();
    // The frame the instancer drew still has the tank, but the world does not:
    // nothing is drawn for it, and the selection forgets it.
    assert_eq!(quads_for(&mut f, &selection), 0);
    selection.forget_the_dead(&f.snap());
    assert!(selection.is_empty());
}

#[test]
fn the_drag_rectangle_is_a_fill_and_an_outline() {
    let mut ui = Ui::new(UiConfig::default());
    ui.begin_frame(UiInput::default(), (W as u32, H as u32), 1.0);
    ui.end_frame();
    let mut layer = ui.world_layer();
    draw_drag_rect(
        &mut layer,
        ScreenRect::from_corners([100.0, 100.0], [300.0, 200.0]),
        1.0,
    );
    assert_eq!(layer.quad_count(), 1 + 4);
    // Nothing for a rectangle with no area.
    let mut empty = Ui::new(UiConfig::default());
    empty.begin_frame(UiInput::default(), (W as u32, H as u32), 1.0);
    let mut layer = empty.world_layer();
    draw_drag_rect(
        &mut layer,
        ScreenRect::from_corners([5.0, 5.0], [5.0, 5.0]),
        1.0,
    );
    assert_eq!(layer.quad_count(), 0);
}

#[test]
fn the_world_layer_is_cleared_every_frame_and_is_under_the_panels() {
    let mut ui = Ui::new(UiConfig::default());
    ui.begin_frame(UiInput::default(), (W as u32, H as u32), 1.0);
    ui.end_frame();
    draw_drag_rect(
        &mut ui.world_layer(),
        ScreenRect::from_corners([10.0, 10.0], [90.0, 90.0]),
        1.0,
    );
    assert_eq!(ui.underlay().quad_count(), 5);
    assert_eq!(ui.draw_list().quad_count(), 0, "not in the panels' list");
    ui.begin_frame(UiInput::default(), (W as u32, H as u32), 1.0);
    assert_eq!(ui.underlay().quad_count(), 0);
}

/// With the icons over the models (the far zoom band) the ring stays while the model is the larger
/// picture (the uncapped ramp of the icon band at most one half) and goes past it; the bar follows
/// the same switch.
#[test]
fn in_the_icon_overlay_the_ring_goes_past_the_middle_of_the_icon_band() {
    for (alpha, ring) in [
        (0.0, true),
        (0.4, true),
        (0.5, true),
        (0.6, false),
        (1.0, false),
    ] {
        let mut f = frame(0.95, Blend::overlay(alpha));
        let mut selection = local();
        selection.drag(&f.snap(), &f.ids, false);
        let quads = quads_for(&mut f, &selection);
        assert_eq!(
            quads,
            if ring { RING + BAR } else { 3 },
            "icon alpha {alpha}"
        );
    }
}

/// Zoom fix round 4: the selection ring goes round the drawn model, so drawn twice as large it is
/// twice as wide on the screen (the instancer's `DrawnUnit::size` through `SelectionView::mark`).
#[test]
fn the_ring_grows_with_the_drawn_scale_of_the_model() {
    let ring_width = |scale: f32| {
        let mut f = frame_scaled(0.2, Blend::MODELS, scale);
        let mut selection = local();
        selection.drag(&f.snap(), &f.ids, false);
        assert_eq!(selection.len(), 1, "the tank");
        let mut ui = Ui::new(UiConfig::default());
        ui.begin_frame(UiInput::default(), (W as u32, H as u32), 1.0);
        ui.end_frame();
        let mut layer = ui.world_layer();
        let mut view = SelectionView::default();
        let snap = f.snap();
        view.mark(&mut f.instancer, &selection, &snap, &f.geometry, &mut layer);
        let (lo, hi) = bounds(&view.points);
        hi[0] - lo[0]
    };
    let (one, two) = (ring_width(1.0), ring_width(2.0));
    assert!(one > 10.0, "{one}");
    assert!(
        (two / one - 2.0).abs() < 0.1,
        "{one} px at 1, {two} px at 2"
    );
}

/// WP11.6e: the selection ring tones and the health bar fills read against every terrain of the
/// muted look. The terrain colour is its texture mean lit as level ground by the engine's default
/// light (as `terrain.wgsl` does); the ring and the bar are UI colours drawn as they are.
#[test]
fn the_selection_tones_and_the_health_bar_read_against_every_terrain() {
    use sf_render::scene::Lighting;
    use sf_render::terrain_look::TerrainLooks;
    fn lin(s: f32) -> f32 {
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    fn srgb(l: f32) -> f32 {
        let l = l.clamp(0.0, 1.0);
        if l <= 0.003_130_8 {
            12.92 * l
        } else {
            1.055 * l.powf(1.0 / 2.4) - 0.055
        }
    }
    fn lab(c: [f32; 3]) -> [f32; 3] {
        let [r, g, b] = c.map(lin);
        let (x, y, z) = (
            (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047,
            0.2126 * r + 0.7152 * g + 0.0722 * b,
            (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883,
        );
        let f = |t: f32| {
            if t > 0.008856 {
                t.cbrt()
            } else {
                7.787 * t + 16.0 / 116.0
            }
        };
        [
            116.0 * f(y) - 16.0,
            500.0 * (f(x) - f(y)),
            200.0 * (f(y) - f(z)),
        ]
    }
    let de = |a: [f32; 3], b: [f32; 3]| {
        let (a, b) = (lab(a), lab(b));
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    };
    // Level ground: the normal is up, so the light's share is its Y component towards the light.
    let l = Lighting::default();
    let facing = (-l.direction).normalize().y.max(0.0);
    let lit = [
        l.ambient.x + l.color.x * facing,
        l.ambient.y + l.color.y * facing,
        l.ambient.z + l.color.z * facing,
    ];
    let looks = TerrainLooks::embedded();
    let look = shipped_look();
    let tones = [
        ("own ring", color(look.own)),
        ("enemy ring", color(look.enemy)),
        ("neutral ring", color(look.neutral)),
        ("health high", health_color(1.0)),
        ("health mid", health_color(0.5)),
        ("health low", health_color(0.1)),
    ];
    let mut least = f32::MAX;
    for name in ["grass", "road", "water", "rock", "ore", "bridge"] {
        let tex = looks.look_for(name).texture();
        let n = (tex.len() / 4) as f32;
        let mut mean = [0.0_f32; 3];
        for p in tex.chunks(4) {
            for k in 0..3 {
                mean[k] += lin(f32::from(p[k]) / 255.0) / n;
            }
        }
        let ground = [0, 1, 2].map(|k| srgb(mean[k] * lit[k]));
        for (what, c) in tones {
            let tone = [c.0, c.1, c.2].map(|v| f32::from(v) / 255.0);
            let d = de(tone, ground);
            least = least.min(d);
            assert!(d >= MIN_TONE_DE, "{what} {c:?} on {name}: dE {d:.1}");
        }
    }
    println!("least dE of a selection or health tone on any terrain: {least:.1}");
}

/// A ring or bar tone against the rendered terrain mean (the rings are thin lines on top of the
/// terrain, so they need far more than the 12 that two flat patches need).
const MIN_TONE_DE: f32 = 30.0;
