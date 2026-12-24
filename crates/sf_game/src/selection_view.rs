//! What a selection looks like (WP3.3): rings, health bars and the drag
//! rectangle. Presentation only; nothing here reads or changes anything but
//! the picture.
//!
//! * **Close up (models):** a thin ring on the ground around each selected unit,
//!   and four corners around a structure, sized from the model's footprint
//!   (the box the picking uses), laid on the terrain and projected
//!   through the camera, so the ring has the perspective of the ground it lies
//!   on. A health bar floats over the model; over a man only while he is hurt or
//!   pointed at (WP11.17m-2). Every number is `selection_look.ron`.
//! * **Strategic (icons):** the icon of a selected unit is highlighted by the
//!   icon shader (`Instancer::mark_selected` sets the flag; a white outline
//!   drawn outside the icon, clearly thicker than the thin white hover
//!   outline, yellow while a selected icon is hovered; the owner's colour
//!   inside keeps its size), and the health bar sits above the icon. In the icon band the ring is drawn up to the middle of
//!   the band (the uncapped ramp at most one half) and the bar goes with the same switch.
//! * **The drag rectangle** is a translucent fill with an outline.
//!
//! All of it is drawn on the **world layer** of `sf_ui` ([`Ui::world_layer`](sf_ui::Ui::world_layer)):
//! one list of coloured quads, uploaded with the rest of the UI and drawn in
//! one draw call under the panels, however many units are selected. The
//! scratch buffer is reused, so a frame with a selection does not allocate
//! once it has been seen at its largest; with nothing selected the pass is
//! skipped altogether and the bench scene pays nothing.

use std::collections::BTreeMap;
use std::f32::consts::TAU;
use std::sync::OnceLock;

use sf_data::selection_look::{Bar, Rgba, SelectionLook};
use sf_data::units::{Category, UnitDefs};
use sf_render::glam::{Mat4, Vec3};
use sf_render::icons::Dominant;
use sf_render::pick::project_px;
use sf_render::{Blend, DrawnUnit, Instancer, ScreenRect, UnitId};
use sf_sim::{EntityId, Kind};
use sf_ui::{Color, Layer, Rect, RingLook};

use crate::sandbox::NEUTRAL;
use crate::selection::{Selection, facts};
use crate::sim_snapshot::SimSnapshot;

/// Points on a unit's ring that are projected: its right, front, left and back
/// ([`Layer::ring`] lays a painted quarter between two of them).
const RING_POINTS: usize = 4;

/// The shipped look, read once.
pub fn shipped_look() -> &'static SelectionLook {
    static LOOK: OnceLock<SelectionLook> = OnceLock::new();
    LOOK.get_or_init(SelectionLook::embedded)
}

/// The rings as [`sf_ui::Ui::set_rings`] paints them.
pub fn ring_look() -> RingLook {
    let r = shipped_look().ring;
    RingLook {
        line: f32::from(r.line_tenths) / 10.0,
        shade: f32::from(r.shade_tenths) / 10.0,
        shade_alpha: f32::from(r.shade_pct) / 100.0,
        fill_alpha: f32::from(r.fill_pct) / 100.0,
    }
}

/// What sort of thing `kind` is, from the shipped unit table.
pub fn category_of(kind: Kind) -> Option<Category> {
    static KINDS: OnceLock<BTreeMap<u16, Category>> = OnceLock::new();
    let read = || {
        let defs = UnitDefs::embedded();
        defs.units().iter().map(|d| (d.kind, d.category)).collect()
    };
    KINDS.get_or_init(read).get(&kind.0).copied()
}

fn color(c: Rgba) -> Color {
    Color(c.0, c.1, c.2, c.3)
}

/// The health bar's fill: green, then amber, then red.
pub fn health_color(fraction: f32) -> Color {
    let h = &shipped_look().health;
    if fraction > f32::from(h.hurt_pct) / 100.0 {
        color(h.good)
    } else if fraction > f32::from(h.bad_pct) / 100.0 {
        color(h.hurt)
    } else {
        color(h.bad)
    }
}

/// Whether the bar of a marked thing shows: one that shows only `when_needed` needs its thing hurt or
/// pointed at.
pub fn bar_shows(bar: &Bar, hurt: bool, pointed_at: bool) -> bool {
    !bar.when_needed || hurt || pointed_at
}

/// The shape of a ring on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GroundShape {
    /// A circle of this radius in metres.
    Circle(f32),
    /// A rectangle `along` the facing by `across` it, in metres.
    Rect { along: f32, across: f32 },
}

/// The outline of `shape` on the ground around `centre`, turned by `steps`
/// (1/256 turns), projected to the screen into `out` (cleared first).
/// A circle is its right, front, left and back point. `false`, with `out` unusable, when any point is behind
/// the camera.
pub fn ground_loop(
    view_proj: &Mat4,
    viewport: [f32; 2],
    centre: Vec3,
    steps: f32,
    shape: GroundShape,
    out: &mut Vec<[f32; 2]>,
) -> bool {
    out.clear();
    let (s, c) = (steps * (TAU / 256.0)).sin_cos();
    let mut push = |local: Vec3| {
        let p = centre + Vec3::new(local.x * c - local.z * s, 0.0, local.x * s + local.z * c);
        project_px(view_proj, p, viewport).map(|(px, _)| out.push(px))
    };
    match shape {
        GroundShape::Circle(radius) => {
            for i in 0..RING_POINTS {
                let a = TAU * i as f32 / RING_POINTS as f32;
                if push(Vec3::new(a.cos() * radius, 0.0, a.sin() * radius)).is_none() {
                    return false;
                }
            }
        }
        GroundShape::Rect { along, across } => {
            let (hx, hz) = (0.5 * along, 0.5 * across);
            for (x, z) in [(-hx, -hz), (hx, -hz), (hx, hz), (-hx, hz)] {
                if push(Vec3::new(x, 0.0, z)).is_none() {
                    return false;
                }
            }
        }
    }
    true
}

/// The mark a selected thing gets: a box for a structure, a circle for anything else, a narrower one for a
/// man, from the box of its model.
pub fn mark_shape(category: Option<Category>, size: [f32; 3]) -> GroundShape {
    let look = shipped_look();
    let grow = match category {
        Some(Category::Structure) => {
            let margin = 2.0 * f32::from(look.structure.margin_cm) / 100.0;
            return GroundShape::Rect {
                along: size[0] + margin,
                across: size[2] + margin,
            };
        }
        Some(Category::Infantry) => look.infantry.grow_pct,
        _ => look.vehicle.grow_pct,
    };
    GroundShape::Circle(0.5 * size[0].max(size[2]) * f32::from(grow) / 100.0)
}

/// The camera and the screen of the frame, as the drawing needs them.
#[derive(Clone, Copy, Debug)]
pub struct FrameGeometry {
    pub view_proj: Mat4,
    /// Window size in physical pixels.
    pub viewport: [f32; 2],
    /// The UI scale: line widths and bars follow it.
    pub ui_scale: f32,
    /// The model/icon blend of the frame.
    pub blend: Blend,
    /// Side of an icon in physical pixels (`Instancer::icon_params`).
    pub icon_px: f32,
}

/// Draws the selection feedback. Keeps a scratch buffer between frames.
#[derive(Default)]
pub struct SelectionView {
    points: Vec<[f32; 2]>,
    /// What the pointer is on.
    pointed_at: Option<EntityId>,
}

/// The entity a render handle stands for.
pub fn entity_of(id: UnitId) -> EntityId {
    EntityId::new(id.index(), id.generation())
}

impl SelectionView {
    /// What the pointer is on this frame: a selected man shows his bar then.
    pub fn point_at(&mut self, id: Option<EntityId>) {
        self.pointed_at = id;
    }

    /// Marks the selected and inspected units in the instancer's frame (their
    /// icons get the selected outline, so call it before the icons are
    /// uploaded) and draws a ring and a health bar for each on `layer`.
    /// Does nothing at all, not even a pass over the units, with nothing to
    /// mark.
    pub fn mark(
        &mut self,
        instancer: &mut Instancer,
        selection: &Selection,
        world: &SimSnapshot,
        frame: &FrameGeometry,
        layer: &mut Layer<'_>,
    ) {
        if selection.is_empty() && selection.inspected().is_none() {
            return;
        }
        instancer.mark_selected(
            |id| selection.is_marked(entity_of(id)),
            |unit| self.draw_unit(layer, frame, selection, world, unit),
        );
    }

    fn draw_unit(
        &mut self,
        layer: &mut Layer<'_>,
        frame: &FrameGeometry,
        selection: &Selection,
        world: &SimSnapshot,
        unit: DrawnUnit,
    ) {
        let id = entity_of(unit.id);
        let (Some(view), scale) = (world.get(id), frame.ui_scale) else {
            return;
        };
        let look = shipped_look();
        let category = facts(world, id).and_then(|f| category_of(f.kind));
        let bar = match category {
            Some(Category::Structure) => look.structure.bar,
            Some(Category::Infantry) => look.infantry.bar,
            _ => look.vehicle.bar,
        };
        let tone = color(if selection.inspected() == Some(id) {
            if view.owner.0 == NEUTRAL {
                look.neutral
            } else {
                look.enemy
            }
        } else {
            look.own
        });

        // The ring, while the model is the larger picture (the models stay drawn at every zoom, but
        // in the far band where the icon is mostly opaque the icon's own outline shows the selection),
        // and its width for the bar.
        let centre = Vec3::from(unit.centre);
        let shape = mark_shape(category, unit.size);
        // A round ring does not turn with its unit: its width on the screen would flicker.
        let steps = match shape {
            GroundShape::Circle(_) => 0.0,
            GroundShape::Rect { .. } => unit.steps,
        };
        let mut width = None;
        if frame.blend.dominant() == Dominant::Model
            && ground_loop(
                &frame.view_proj,
                frame.viewport,
                centre,
                steps,
                shape,
                &mut self.points,
            )
        {
            match (shape, self.points.as_slice()) {
                (GroundShape::Circle(_), &[a, b, c, d]) => {
                    if let Some((at, _)) = project_px(&frame.view_proj, centre, frame.viewport) {
                        layer.ring(at, [a, b, c, d], scale, tone);
                    }
                }
                _ => corners(layer, &self.points, look, scale, tone),
            }
            let (lo, hi) = self
                .points
                .iter()
                .fold((f32::MAX, f32::MIN), |(lo, hi), p| {
                    (lo.min(p[0]), hi.max(p[0]))
                });
            width = Some(hi - lo);
        }

        // The health bar: over the model while it is the larger picture,
        // over the icon beyond.
        let full = world.stats_of(id).map_or(0, |s| s.hp);
        if full == 0 {
            return;
        }
        let fraction = (view.hp as f32 / full as f32).clamp(0.0, 1.0);
        if !bar_shows(&bar, fraction < 1.0, self.pointed_at == Some(id)) {
            return;
        }
        let bar_h = (f32::from(bar.height_px) * scale).round().max(2.0);
        let gap = f32::from(look.health.gap_px) * scale;
        let (cx, bottom, bar_w) = if frame.blend.dominant() == Dominant::Model {
            let top = centre + Vec3::new(0.0, unit.size[1], 0.0);
            let Some((p, _)) = project_px(&frame.view_proj, top, frame.viewport) else {
                return;
            };
            let mark = width.unwrap_or(0.0) * f32::from(bar.of_mark_pct) / 100.0;
            (p[0], p[1] - gap, mark)
        } else {
            let Some((p, _)) = project_px(
                &frame.view_proj,
                Vec3::from(unit.icon_anchor),
                frame.viewport,
            ) else {
                return;
            };
            (p[0], p[1] - 0.5 * frame.icon_px - gap, 1.6 * frame.icon_px)
        };
        let bar_w = bar_w
            .clamp(
                f32::from(bar.width_px.0) * scale,
                f32::from(bar.width_px.1) * scale,
            )
            .round();
        let (x, y) = ((cx - 0.5 * bar_w).round(), (bottom - bar_h).round());
        let one = scale.round().max(1.0);
        layer.fill(
            Rect::new(x - one, y - one, bar_w + 2.0 * one, bar_h + 2.0 * one),
            color(look.health.edge),
        );
        layer.fill(Rect::new(x, y, bar_w, bar_h), color(look.health.back));
        layer.fill(
            Rect::new(x, y, (bar_w * fraction).round(), bar_h),
            health_color(fraction),
        );
    }
}

/// The four corners of a box on the ground: a light line over a wider dark one, so they read on light and on
/// dark ground.
fn corners(
    layer: &mut Layer<'_>,
    points: &[[f32; 2]],
    look: &SelectionLook,
    scale: f32,
    tone: Color,
) {
    let c = &look.structure;
    let (line, under) = (
        f32::from(c.line_tenths) / 10.0 * scale,
        f32::from(c.under_tenths) / 10.0 * scale,
    );
    let arm = f32::from(c.arm_pct) / 100.0;
    let n = points.len();
    for (width, ink) in [(line + 2.0 * under, color(c.under)), (line, tone)] {
        for (i, &at) in points.iter().enumerate() {
            let to = |end: [f32; 2]| {
                [
                    at[0] + (end[0] - at[0]) * arm,
                    at[1] + (end[1] - at[1]) * arm,
                ]
            };
            let (before, after) = (to(points[(i + n - 1) % n]), to(points[(i + 1) % n]));
            layer.polyline(&[before, at, after], false, width, ink);
        }
    }
}

/// Draws the drag rectangle.
pub fn draw_drag_rect(layer: &mut Layer<'_>, rect: ScreenRect, ui_scale: f32) {
    let r = Rect::new(rect.x0, rect.y0, rect.width(), rect.height());
    let look = &shipped_look().drag;
    layer.fill(r, color(look.fill));
    let line = f32::from(look.line_tenths) / 10.0;
    layer.outline(r, (line * ui_scale).round().max(1.0), color(look.line));
}

#[cfg(test)]
mod tests;
