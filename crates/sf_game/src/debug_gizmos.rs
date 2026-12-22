//! Debug gizmo lines (WP1.18, `docs/rules/debug_gizmos.md`): the F1 panel's six "Debug lines"
//! toggles ([`GizmoToggles`]), off by default. [`fill`] reads the current snapshot, the renderer's
//! last frame and `debug_look.ron` and appends world-space lines to the buffer the runner hands to
//! [`sf_render::renderer::Renderer::set_gizmos`].

use sf_data::debug_look::DebugLook;
use sf_math::render_bridge::{METRES_PER_CELL, cells_to_metres, vec2_cells_to_metres};
use sf_render::frustum::Aabb;
use sf_render::gizmo::Gizmos;
use sf_render::glam::Mat4;
use sf_render::shadow::ShadowInstance;
use sf_render::sun_shadow::{self, LightFrame};

use crate::sim_snapshot::SimSnapshot;

/// The F1 panel's six "Debug lines" checkboxes; every one starts off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GizmoToggles {
    pub weapon_range: bool,
    pub footprints: bool,
    pub body_radius: bool,
    pub haze_islands: bool,
    pub sun_fit: bool,
    pub terrain_tiles: bool,
}

impl GizmoToggles {
    /// Whether any category is on.
    pub fn any(&self) -> bool {
        self.weapon_range
            || self.footprints
            || self.body_radius
            || self.haze_islands
            || self.sun_fit
            || self.terrain_tiles
    }
}

/// Whether the gizmos should be filled this frame: some toggle is on, and the frame is neither a
/// contact sheet (`--shots`) nor a benchmark run (`--bench`), where gizmos stay off like every other
/// debug overlay.
pub fn active(toggles: &GizmoToggles, shots: bool, bench: bool) -> bool {
    toggles.any() && !shots && !bench
}

/// Appends this frame's debug lines to `out` (cleared by the caller first): weapon range and body
/// circles on units, footprint outlines on structures, one outline per haze island, the sun's fitted
/// box and the camera footprint it was fitted to, and the terrain's chunk boxes by level or culled.
/// Every category only draws what its toggle asks for.
#[allow(clippy::too_many_arguments)]
pub fn fill(
    out: &mut Gizmos,
    toggles: &GizmoToggles,
    look: &DebugLook,
    snap: &SimSnapshot,
    alpha: f32,
    map: &sf_data::map::Map,
    camera_view_proj: Mat4,
    ground_range: (f32, f32),
    shadows: &[ShadowInstance],
    sun: Option<LightFrame>,
    tiles: &[(Aabb, Option<u8>)],
) {
    let g = &look.gizmos;
    let height = |x: f32, z: f32| map.height_at(x, z);
    if toggles.weapon_range || toggles.body_radius {
        let a = alpha.clamp(0.0, 1.0);
        for view in snap.views() {
            let Some(stats) = snap.stats_for(view) else {
                continue;
            };
            let prev = vec2_cells_to_metres(view.prev_pos);
            let cur = vec2_cells_to_metres(view.pos);
            let centre = [
                prev[0] + (cur[0] - prev[0]) * a,
                prev[1] + (cur[1] - prev[1]) * a,
            ];
            if toggles.weapon_range {
                let radius = cells_to_metres(stats.weapon_range);
                if radius > 0.0 {
                    out.ground_circle(
                        centre,
                        radius,
                        g.circle_segments,
                        g.lift_m,
                        height,
                        g.weapon_range,
                    );
                }
            }
            if toggles.body_radius {
                let radius = cells_to_metres(stats.size) * 0.5;
                if radius > 0.0 {
                    out.ground_circle(centre, radius, g.circle_segments, g.lift_m, height, g.body);
                }
            }
        }
    }
    if toggles.footprints {
        for &(_, anchor, w, h) in snap.plinths() {
            let min = [
                anchor.x as f32 * METRES_PER_CELL,
                anchor.y as f32 * METRES_PER_CELL,
            ];
            let max = [
                min[0] + f32::from(w) * METRES_PER_CELL,
                min[1] + f32::from(h) * METRES_PER_CELL,
            ];
            out.ground_rect(min, max, g.lift_m, height, g.footprint);
        }
    }
    if toggles.haze_islands {
        for s in shadows {
            island_outline(out, s, g.lift_m, g.haze_island);
        }
    }
    if toggles.sun_fit
        && let Some(light) = sun
    {
        out.clip_box(light.view_proj.inverse(), g.sun_fit);
        for (a, b) in footprint_edges(camera_view_proj, ground_range) {
            out.line(a, b, g.sun_fit);
        }
    }
    if toggles.terrain_tiles {
        for &(aabb, level) in tiles {
            let colour = if level.is_some() {
                g.tile_drawn
            } else {
                g.tile_culled
            };
            out.box_lines(aabb.min.to_array(), aabb.max.to_array(), colour);
        }
    }
}

/// The outline of one contact shadow's clear island: the shadow's own rotated rectangle (`ShadowInstance::shape`
/// at `ShadowInstance::centre`), lifted a little more to clear the decal. Approximate: the GPU island's
/// edge is a softened superellipse a little outside this rectangle (`docs/rules/debug_gizmos.md`).
fn island_outline(out: &mut Gizmos, s: &ShadowInstance, lift: f32, colour: [f32; 4]) {
    let [cx, cy, cz, _] = s.centre;
    let [half_along, half_across, facing, _] = s.shape;
    let (sin, cos) = facing.sin_cos();
    let along = [cos * half_along, sin * half_along];
    let across = [-sin * half_across, cos * half_across];
    let y = cy + lift;
    let corners = [
        [cx - along[0] - across[0], y, cz - along[1] - across[1]],
        [cx + along[0] - across[0], y, cz + along[1] - across[1]],
        [cx + along[0] + across[0], y, cz + along[1] + across[1]],
        [cx - along[0] + across[0], y, cz - along[1] + across[1]],
    ];
    for i in 0..4 {
        out.line(corners[i], corners[(i + 1) % 4], colour);
    }
}

/// The camera's footprint on the ground as four edges (one per side, at the far height of each
/// corner): [`sun_shadow::footprint`] returns two points per corner (the near and far clamp height),
/// the second of each pair.
fn footprint_edges(camera_view_proj: Mat4, ground_range: (f32, f32)) -> Vec<([f32; 3], [f32; 3])> {
    let pts = sun_shadow::footprint(camera_view_proj, ground_range);
    if pts.len() != 8 {
        return Vec::new();
    }
    let corners: Vec<[f32; 3]> = (0..4).map(|i| pts[i * 2 + 1].to_array()).collect();
    (0..4).map(|i| (corners[i], corners[(i + 1) % 4])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_sim::Cell;

    fn flat_map() -> sf_data::map::Map {
        sf_data::map::Map::from_parts(
            8,
            8,
            1.0,
            vec!["grass".to_owned()],
            vec![0u16; 9 * 9],
            vec![0u8; 64],
        )
        .unwrap()
    }

    fn fill_for(
        toggles: &GizmoToggles,
        snap: &SimSnapshot,
        shadows: &[ShadowInstance],
        sun: Option<LightFrame>,
        tiles: &[(Aabb, Option<u8>)],
    ) -> Gizmos {
        let look = DebugLook::embedded();
        let map = flat_map();
        let mut out = Gizmos::new(4096);
        fill(
            &mut out,
            toggles,
            &look,
            snap,
            1.0,
            &map,
            Mat4::IDENTITY,
            (0.0, 10.0),
            shadows,
            sun,
            tiles,
        );
        out
    }

    fn sample_shadow() -> ShadowInstance {
        ShadowInstance {
            centre: [12.0, 0.2, 8.0, 1.0],
            shape: [2.0, 1.0, 0.0, 0.3],
            ground: [0.0; 4],
            colour: [0.0, 0.0, 0.0, 0.4],
        }
    }

    fn sample_sun() -> LightFrame {
        LightFrame {
            view_proj: Mat4::IDENTITY,
            extent: 20.0,
            texel: 0.1,
        }
    }

    fn sample_tiles() -> Vec<(Aabb, Option<u8>)> {
        vec![
            (
                Aabb::new(
                    sf_render::glam::Vec3::new(0.0, 0.0, 0.0),
                    sf_render::glam::Vec3::new(4.0, 1.0, 4.0),
                ),
                Some(0u8),
            ),
            (
                Aabb::new(
                    sf_render::glam::Vec3::new(4.0, 0.0, 0.0),
                    sf_render::glam::Vec3::new(8.0, 1.0, 4.0),
                ),
                None,
            ),
        ]
    }

    #[test]
    fn all_toggles_off_fill_nothing() {
        let (views, table) = SimSnapshot::test_views(&[("light_tank", 0, 10, 10, 400)]);
        let snap = SimSnapshot::of_views(views, table);
        let out = fill_for(
            &GizmoToggles::default(),
            &snap,
            &[sample_shadow()],
            Some(sample_sun()),
            &sample_tiles(),
        );
        assert_eq!(out.lines.len(), 0);
    }

    #[test]
    fn a_weapon_range_circle_has_the_radius_of_the_stats() {
        let (views, table) =
            SimSnapshot::test_views(&[("light_tank", 0, 10, 10, 400), ("engineer", 0, 20, 20, 25)]);
        let snap = SimSnapshot::of_views(views, table);
        let toggles = GizmoToggles {
            weapon_range: true,
            ..GizmoToggles::default()
        };
        let out = fill_for(&toggles, &snap, &[], None, &[]);
        // light_tank's cannon has a range of 5 cells; engineer has no weapon, so no circle for it.
        let segments = DebugLook::embedded().gizmos.circle_segments as usize;
        assert_eq!(out.lines.len(), segments);
        let centre = [10.5 * METRES_PER_CELL, 10.5 * METRES_PER_CELL];
        let radius = 5.0 * METRES_PER_CELL;
        for line in &out.lines {
            for p in [line.a, line.b] {
                let dist = ((p[0] - centre[0]).powi(2) + (p[2] - centre[1]).powi(2)).sqrt();
                assert!((dist - radius).abs() < 1e-2);
            }
        }
    }

    #[test]
    fn a_body_circle_has_half_the_size() {
        let (views, table) = SimSnapshot::test_views(&[("light_tank", 0, 10, 10, 400)]);
        let snap = SimSnapshot::of_views(views, table);
        let toggles = GizmoToggles {
            body_radius: true,
            ..GizmoToggles::default()
        };
        let out = fill_for(&toggles, &snap, &[], None, &[]);
        let centre = [10.5 * METRES_PER_CELL, 10.5 * METRES_PER_CELL];
        // light_tank's size is 1.2 cells; the radius is half of that, in metres.
        let radius = 1.2 * METRES_PER_CELL * 0.5;
        let segments = DebugLook::embedded().gizmos.circle_segments as usize;
        assert_eq!(out.lines.len(), segments);
        for line in &out.lines {
            for p in [line.a, line.b] {
                let dist = ((p[0] - centre[0]).powi(2) + (p[2] - centre[1]).powi(2)).sqrt();
                assert!((dist - radius).abs() < 1e-2);
            }
        }
    }

    #[test]
    fn a_footprint_outline_covers_the_cells_of_the_structure() {
        let (views, table) = SimSnapshot::test_views(&[("power_plant", 0, 3, 3, 600)]);
        let mut snap = SimSnapshot::of_views(views, table);
        snap.set_plinths_for_test(vec![(0, Cell::new(3, 3), 2, 3)]);
        let toggles = GizmoToggles {
            footprints: true,
            ..GizmoToggles::default()
        };
        let out = fill_for(&toggles, &snap, &[], None, &[]);
        assert_eq!(out.lines.len(), 4);
        let min = [3.0 * METRES_PER_CELL, 3.0 * METRES_PER_CELL];
        let max = [5.0 * METRES_PER_CELL, 6.0 * METRES_PER_CELL];
        let corners = [
            [min[0], min[1]],
            [max[0], min[1]],
            [max[0], max[1]],
            [min[0], max[1]],
        ];
        let near =
            |p: [f32; 4], c: [f32; 2]| (p[0] - c[0]).abs() < 1e-3 && (p[2] - c[1]).abs() < 1e-3;
        for line in &out.lines {
            for p in [line.a, line.b] {
                assert!(
                    corners.iter().any(|&c| near(p, c)),
                    "{p:?} is not a footprint corner"
                );
            }
        }
        for c in corners {
            assert!(
                out.lines.iter().any(|l| near(l.a, c)) && out.lines.iter().any(|l| near(l.b, c)),
                "corner {c:?} is missing"
            );
        }
    }

    #[test]
    fn one_island_outline_per_contact_shadow() {
        let (views, table) = SimSnapshot::test_views(&[]);
        let snap = SimSnapshot::of_views(views, table);
        let shadows = [sample_shadow(), sample_shadow()];
        let toggles = GizmoToggles {
            haze_islands: true,
            ..GizmoToggles::default()
        };
        let out = fill_for(&toggles, &snap, &shadows, None, &[]);
        assert_eq!(out.lines.len(), shadows.len() * 4);
    }

    #[test]
    fn the_sun_box_has_twelve_edges_and_the_footprint_four() {
        let (views, table) = SimSnapshot::test_views(&[]);
        let snap = SimSnapshot::of_views(views, table);
        let toggles = GizmoToggles {
            sun_fit: true,
            ..GizmoToggles::default()
        };
        let out = fill_for(&toggles, &snap, &[], Some(sample_sun()), &[]);
        assert_eq!(out.lines.len(), 16);
    }

    #[test]
    fn culled_and_drawn_tiles_get_their_own_colour() {
        let (views, table) = SimSnapshot::test_views(&[]);
        let snap = SimSnapshot::of_views(views, table);
        let toggles = GizmoToggles {
            terrain_tiles: true,
            ..GizmoToggles::default()
        };
        let tiles = sample_tiles();
        let out = fill_for(&toggles, &snap, &[], None, &tiles);
        assert_eq!(out.lines.len(), 24);
        let look = DebugLook::embedded();
        let drawn: Vec<_> = out.lines[..12].iter().collect();
        let culled: Vec<_> = out.lines[12..].iter().collect();
        assert!(drawn.iter().all(|l| l.colour == look.gizmos.tile_drawn));
        assert!(culled.iter().all(|l| l.colour == look.gizmos.tile_culled));
    }

    #[test]
    fn nothing_is_filled_under_shots_or_bench() {
        let on = GizmoToggles {
            weapon_range: true,
            ..GizmoToggles::default()
        };
        assert!(active(&on, false, false));
        assert!(!active(&on, true, false));
        assert!(!active(&on, false, true));
        assert!(!active(&GizmoToggles::default(), false, false));
    }
}
