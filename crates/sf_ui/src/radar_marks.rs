//! What moves on the radar map (WP11.17m-3, `docs/rules/hud.md`, "The map"): the marks of units and
//! structures, the camera's frame and the look of the beam. Each mark is one quad: its shape stands in the atlas at the
//! size it is drawn at, white with a dark edge, and takes the owner's colour.
//!
//! The shape says what a thing is and whose: the player's own stand square (a square, an upright triangle, a
//! dot), an enemy's are turned (a diamond, a triangle on its tip, a cross).

use serde::Deserialize;

use crate::atlas::AtlasRect;
use crate::color::Color;
use crate::draw::{Beam, Texture};
use crate::layout::Rect;
use crate::ui::Ui;

/// What a mark stands for. The order is the painter's: a later one lies over an earlier one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MarkKind {
    LargeStructure,
    Structure,
    Vessel,
    Vehicle,
    Soldier,
}

/// Whose a mark is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MarkSide {
    Neutral,
    Own,
    Foe,
}

const KINDS: [MarkKind; 5] = [
    MarkKind::LargeStructure,
    MarkKind::Structure,
    MarkKind::Vessel,
    MarkKind::Vehicle,
    MarkKind::Soldier,
];
const SIDES: [MarkSide; 3] = [MarkSide::Neutral, MarkSide::Own, MarkSide::Foe];

/// A mark on the map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    /// Where, in metres.
    pub at: (f32, f32),
    pub kind: MarkKind,
    pub side: MarkSide,
    pub color: Color,
}

/// The sizes of the marks.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarksLook {
    /// How wide each kind is, tenths of a logical pixel: in the full and in the compact HUD.
    pub large_structure: (u16, u16),
    pub structure: (u16, u16),
    pub vessel: (u16, u16),
    pub vehicle: (u16, u16),
    pub soldier: (u16, u16),
    /// A structure on at least this many cells is a large one.
    pub large_cells: u16,
    /// The dark edge: its width, tenths of a logical pixel, and its strength.
    pub edge: u16,
    pub edge_alpha: u8,
    /// How far the colours of the units (not of the structures) go towards white, permille.
    pub lift: u16,
    /// Two units of one side and kind that are nearer to each other than this, tenths of a logical pixel, are
    /// moved apart up to it.
    pub apart: u16,
    /// A structure that was seen and is not seen now.
    pub ghost: Color,
}

impl MarksLook {
    pub(crate) fn check(&self) -> Result<(), String> {
        for (name, (full, compact)) in [
            ("large_structure", self.large_structure),
            ("structure", self.structure),
            ("vessel", self.vessel),
            ("vehicle", self.vehicle),
            ("soldier", self.soldier),
        ] {
            if ![full, compact].iter().all(|v| (20..=200).contains(v)) {
                return Err(format!("marks.{name} must be 20 to 200 tenths of a pixel"));
            }
        }
        if self.edge > 40 || self.lift > 1000 || self.apart > 60 {
            return Err(
                "marks.edge must be at most 40, marks.lift at most 1000, marks.apart at most 60"
                    .into(),
            );
        }
        Ok(())
    }

    fn width(&self, kind: MarkKind, compact: bool) -> f32 {
        let (full, small) = match kind {
            MarkKind::LargeStructure => self.large_structure,
            MarkKind::Structure => self.structure,
            MarkKind::Vessel => self.vessel,
            MarkKind::Vehicle => self.vehicle,
            MarkKind::Soldier => self.soldier,
        };
        f32::from(if compact { small } else { full }) / 10.0
    }

    /// The colour a mark of `kind` has for the owner's colour `c`.
    pub fn colour(&self, kind: MarkKind, c: Color) -> Color {
        if kind <= MarkKind::Structure {
            return c;
        }
        let lift = |v: u8| v + ((255 - u32::from(v)) * u32::from(self.lift) / 1000) as u8;
        Color(lift(c.0), lift(c.1), lift(c.2), c.3)
    }
}

/// The frame of what the camera sees.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameLook {
    /// The line and the dark on both sides of it, tenths of a logical pixel.
    pub line: u16,
    pub shade: u16,
    pub line_colour: Color,
    pub shade_colour: Color,
    /// Over what lies inside.
    pub fill: Color,
}

impl FrameLook {
    pub(crate) fn check(&self) -> Result<(), String> {
        match (5..=40).contains(&self.line) && self.shade <= 40 {
            true => Ok(()),
            false => Err("frame.line must be 5 to 40, frame.shade at most 40".into()),
        }
    }
}

/// The beam that goes round: light over the map, under the marks.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SweepLook {
    /// How long one turn takes.
    pub turn_ms: u32,
    /// The part of a turn the light trails behind the beam, permille.
    pub trail: u16,
    /// How far it reaches, permille of the map's shorter side.
    pub reach: u16,
    pub light: Color,
    /// How much of the light is left where the map was never seen, permille.
    pub unseen: u16,
}

impl SweepLook {
    pub(crate) fn check(&self) -> Result<(), String> {
        match self.turn_ms >= 1000
            && (1..=900).contains(&self.trail)
            && self.reach.max(self.unseen) <= 1000
        {
            true => Ok(()),
            false => {
                Err("sweep: turn_ms from 1000, trail 1 to 900, reach and unseen to 1000".into())
            }
        }
    }

    /// The part of a turn the beam has made at `ms`.
    pub fn turn(&self, ms: u64) -> f32 {
        (ms % u64::from(self.turn_ms)) as f32 / self.turn_ms as f32
    }

    /// The beam at `turn`; `None` = no light at all.
    pub(crate) fn beam(&self, turn: Option<f32>) -> Beam {
        Beam {
            reach: f32::from(self.reach) / 1000.0,
            turn: turn.unwrap_or(0.0),
            trail: f32::from(self.trail) / 1000.0,
            unseen: f32::from(self.unseen) / 1000.0,
            light: turn.map_or(Color(0, 0, 0, 0), |_| self.light),
        }
    }
}

/// How far `(x, y)` lies outside the shape of half the width `r`, in texels.
fn outside(kind: MarkKind, side: MarkSide, x: f32, y: f32, r: f32) -> f32 {
    const SLANT: f32 = std::f32::consts::FRAC_1_SQRT_2;
    let foe = side == MarkSide::Foe;
    // Upright for the player's own, on its tip for an enemy's.
    let up = if foe { -y } else { y };
    match kind {
        MarkKind::LargeStructure | MarkKind::Structure if foe => {
            (x.abs() + y.abs() - r * 1.3) * SLANT
        }
        MarkKind::LargeStructure | MarkKind::Structure => x.abs().max(y.abs()) - r,
        // A hull: wide at the deck, narrow at the keel.
        MarkKind::Vessel => {
            let hull = (x.abs() - r * 1.15 + (up + r * 0.55) * 0.6) * 0.86;
            hull.max(up.abs() - r * 0.55)
        }
        MarkKind::Vehicle => {
            let sides = x.abs() * 0.894 - (up + r) * 0.447;
            sides.max(up - r * 0.85)
        }
        MarkKind::Soldier if foe => {
            let (a, b) = ((x + y) * SLANT, (x - y) * SLANT);
            let bar = |along: f32, off: f32| (along.abs() - r * 1.45).max(off.abs() - r * 0.5);
            bar(a, b).min(bar(b, a))
        }
        MarkKind::Soldier => x.hypot(y) - r,
    }
}

/// From this many marks of one side and kind on they are moved apart less, by as many times as there are more: a
/// bound on the work in a crowd, where there is no room to move to. An engine constant.
const MANY: usize = 500;

/// Where the marks of one side and kind at `at` (pixels, from north to south) are drawn: two that are nearer
/// than `apart` go half of what is missing each, on the line between them, and none goes further than `apart`
/// from its place. Every pair that is really near counts, whatever its place in the order, and a pair counts for
/// nothing at the moment it comes near: so it changes smoothly as they move, also when two change their order.
/// (Two that walk straight through each other do change sides.)
fn moved_apart(at: &[(f32, f32)], apart: f32) -> Vec<(f32, f32)> {
    let apart = apart * (MANY as f32 / at.len().max(1) as f32).min(1.0);
    let mut push = vec![(0.0_f32, 0.0_f32); at.len()];
    for (i, a) in at.iter().enumerate() {
        for (j, b) in at.iter().enumerate().skip(i + 1) {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            if dy >= apart {
                break;
            }
            let far = dx.hypot(dy);
            if far >= apart {
                continue;
            }
            // On one spot: side by side.
            let (ux, uy) = match far > 1e-3 {
                true => (dx / far, dy / far),
                false => (1.0, 0.0),
            };
            let half = (apart - far) * 0.5;
            push[i] = (push[i].0 - ux * half, push[i].1 - uy * half);
            push[j] = (push[j].0 + ux * half, push[j].1 + uy * half);
        }
    }
    let moved = at.iter().zip(push).map(|(a, p)| {
        let k = (apart / p.0.hypot(p.1).max(1e-3)).min(1.0);
        (a.0 + p.0 * k, a.1 + p.1 * k)
    });
    moved.collect()
}

/// The marks in the atlas, for one size of the map.
#[derive(Clone, Debug, Default)]
pub struct MarkSheet {
    /// The room taken once, and what is drawn in it now.
    room: Option<AtlasRect>,
    made_for: Option<(MarksLook, FrameLook, u32, bool)>,
    /// The side of a mark's square and where its first one stands.
    side: u32,
    /// The widths of the frame's quads, line and shade.
    widths: [f32; 2],
}

/// The largest square of a mark, in texels: a larger scale enlarges it.
const MOST: u32 = 34;
/// Texels a pixel across the profile of a line.
const FINE: u32 = 6;

impl MarkSheet {
    const ROOM: (u32, u32) = (KINDS.len() as u32 * MOST, SIDES.len() as u32 * MOST + 6);

    fn cell(&self, kind: MarkKind, side: MarkSide) -> Option<AtlasRect> {
        let room = self.room?;
        let (k, s) = (kind as u32, side as u32);
        Some(AtlasRect {
            x: room.x + k * self.side,
            y: room.y + s * self.side,
            w: self.side,
            h: self.side,
        })
    }
}

impl Ui {
    /// Room in the atlas for the marks of the radar map, taken once. `false` when there is none.
    pub fn reserve_marks(&mut self) -> bool {
        if self.marks.room.is_none() {
            self.marks.room = self.atlas.alloc(MarkSheet::ROOM.0, MarkSheet::ROOM.1);
        }
        self.marks.room.is_some()
    }

    /// Draws the shapes of the marks for this scale, when they are not there yet.
    fn make_marks(&mut self, marks: &MarksLook, frame: &FrameLook, compact: bool) {
        let scale = self.scale();
        let want = (marks.clone(), *frame, scale.to_bits(), compact);
        if self.marks.made_for.as_ref() == Some(&want) || !self.reserve_marks() {
            return;
        }
        let Some(room) = self.marks.room else { return };
        let edge = f32::from(marks.edge) / 10.0 * scale;
        let widest = KINDS
            .iter()
            .map(|k| marks.width(*k, compact))
            .fold(0.0, f32::max)
            * scale;
        let side = ((widest * 1.35 + 2.0 * edge).ceil() as u32 + 2).min(MOST);
        // An odd square has a pixel in its middle, an even one an edge: the marks stand on whole pixels.
        let mut texels = vec![0_u8; (room.w * room.h * 4) as usize];
        let mut put = |x: u32, y: u32, level: f32, a: f32| {
            let at = ((y * room.w + x) * 4) as usize;
            let v = (level * 255.0).round() as u8;
            texels[at..at + 4].copy_from_slice(&[v, v, v, (a * 255.0).round() as u8]);
        };
        for (s, whose) in SIDES.into_iter().enumerate() {
            for (k, kind) in KINDS.into_iter().enumerate() {
                let r = marks.width(kind, compact) * scale * 0.5;
                for i in 0..side * side {
                    let (px, py) = (i % side, i / side);
                    let of = |p: u32| p as f32 + 0.5 - side as f32 * 0.5;
                    let d = outside(kind, whose, of(px), of(py), r);
                    let fill = (0.5 - d).clamp(0.0, 1.0);
                    let dark =
                        (0.5 + edge - d).clamp(0.0, 1.0) * f32::from(marks.edge_alpha) / 255.0;
                    let a = fill + dark * (1.0 - fill);
                    let level = if a > 0.0 { fill / a } else { 1.0 };
                    put(k as u32 * side + px, s as u32 * side + py, level, a);
                }
            }
        }
        // Across a line, `FINE` texels a pixel: full in the middle, soft over the last pixel.
        let line = f32::from(frame.line) / 10.0 * scale;
        let shade = line + 2.0 * f32::from(frame.shade) / 10.0 * scale;
        let widths = [line + 1.0, shade + 1.0];
        for (n, wide) in widths.into_iter().enumerate() {
            let texels = Self::profile_texels(wide);
            for x in 0..texels {
                let off = ((x as f32 + 0.5) / texels as f32 - 0.5).abs() * wide;
                let a = (wide * 0.5 - off).clamp(0.0, 1.0);
                for y in 0..3 {
                    put(x, SIDES.len() as u32 * MOST + n as u32 * 3 + y, 1.0, a);
                }
            }
        }
        self.atlas.write(room, &texels);
        (self.marks.side, self.marks.widths) = (side, widths);
        self.marks.made_for = Some(want);
    }

    fn profile_texels(wide: f32) -> u32 {
        ((wide * FINE as f32).ceil() as u32).clamp(4, MarkSheet::ROOM.0)
    }

    /// The marks, at the places `place` gives them; those whose own place is outside `content` are left out, and one that
    /// is moved apart stays inside.
    pub(crate) fn marks(
        &mut self,
        (marks, frame): (&MarksLook, &FrameLook),
        compact: bool,
        content: Rect,
        place: impl Fn((f32, f32)) -> (f32, f32),
        all: impl IntoIterator<Item = Mark>,
    ) {
        self.make_marks(marks, frame, compact);
        let mut order = std::mem::take(&mut self.mark_order);
        order.clear();
        order.extend(all.into_iter().filter(|m| {
            let (x, y) = place(m.at);
            content.contains(x, y)
        }));
        // Soldiers over vehicles over structures; of one kind the enemy's on top, and the southern over the
        // northern, so that in a crowd the dark edge of each stays in sight and nothing jumps.
        order.sort_by(|a, b| {
            let south = a.at.1.total_cmp(&b.at.1);
            (a.kind, a.side).cmp(&(b.kind, b.side)).then(south)
        });
        let side = self.marks.side as f32;
        let apart = f32::from(marks.apart) / 10.0 * self.scale();
        let mut drawn = Vec::with_capacity(order.len());
        for alike in order.chunk_by(|a, b| (a.kind, a.side) == (b.kind, b.side)) {
            let at: Vec<_> = alike.iter().map(|m| place(m.at)).collect();
            match alike[0].kind > MarkKind::Structure {
                true => drawn.extend(moved_apart(&at, apart)),
                false => drawn.extend(at),
            }
        }
        for (m, (x, y)) in order.iter().zip(drawn) {
            if let Some(cell) = self.marks.cell(m.kind, m.side) {
                let x = x.clamp(content.x, content.right());
                let y = y.clamp(content.y, content.bottom());
                let at = Rect::new(
                    (x - side * 0.5).round(),
                    (y - side * 0.5).round(),
                    side,
                    side,
                );
                self.sprite(at, cell, marks.colour(m.kind, m.color));
            }
        }
        self.mark_order = order;
    }

    /// The light over what the camera sees: the area of `points` (pixels), under the marks.
    pub(crate) fn camera_light(&mut self, look: &FrameLook, points: &[(f32, f32)]) {
        if points.len() < 3 {
            return;
        }
        let white = self.skin.white;
        for i in (1..points.len() - 1).step_by(2) {
            let last = points[(i + 2).min(points.len() - 1)];
            let quad = [points[0], points[i], points[i + 1], last];
            let uv = [white.0, white.1, white.0, white.1];
            self.list.quad_points(Texture::Atlas, quad, uv, look.fill);
        }
    }

    /// The camera's frame through `points` (pixels), over the marks.
    pub(crate) fn camera_frame(&mut self, look: &FrameLook, points: &[(f32, f32)]) {
        let Some(room) = self.marks.room.filter(|_| points.len() >= 3) else {
            return;
        };
        for (n, color) in [(1, look.shade_colour), (0, look.line_colour)] {
            let wide = self.marks.widths[n];
            let row = (room.y + SIDES.len() as u32 * MOST + n as u32 * 3) as f32 + 1.5;
            let (from, to) = (room.x as f32, (room.x + Self::profile_texels(wide)) as f32);
            for (i, &a) in points.iter().enumerate() {
                let b = points[(i + 1) % points.len()];
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let long = dx.hypot(dy);
                if long < 1e-3 {
                    continue;
                }
                // A little over each end, so that the corners close.
                let more = (wide - 1.0) * 0.5 / long;
                let (a, b) = (
                    (a.0 - dx * more, a.1 - dy * more),
                    (b.0 + dx * more, b.1 + dy * more),
                );
                let (nx, ny) = (-dy / long * wide * 0.5, dx / long * wide * 0.5);
                // Across the line runs the first coordinate of the texels.
                let quad = [
                    (a.0 + nx, a.1 + ny),
                    (a.0 - nx, a.1 - ny),
                    (b.0 - nx, b.1 - ny),
                    (b.0 + nx, b.1 + ny),
                ];
                self.list
                    .quad_points(Texture::Atlas, quad, [from, row, to, row], color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Which places of a square the shape covers, at its shipped size, 4 places a pixel.
    fn shape(kind: MarkKind, side: MarkSide) -> Vec<bool> {
        let r = crate::radar::RadarLook::embedded().marks.width(kind, false) * 2.0;
        let at = |i: i32| ((i % 61 - 30) as f32, (i / 61 - 30) as f32);
        (0..61 * 61)
            .map(|i| outside(kind, side, at(i).0, at(i).1, r) < 0.0)
            .collect()
    }

    /// Own and enemy are told apart without colour: the shapes of one kind differ in a fifth of their area or
    /// more, and so do the kinds of one side (a large structure is a larger one of the same shape).
    #[test]
    fn the_shapes_differ_by_owner_and_by_kind() {
        let apart = |a: &[bool], b: &[bool]| {
            let differ = a.iter().zip(b).filter(|(a, b)| a != b).count() as f32;
            let area = a.iter().chain(b).filter(|v| **v).count() as f32 * 0.5;
            differ / area
        };
        for kind in KINDS {
            let (own, foe) = (shape(kind, MarkSide::Own), shape(kind, MarkSide::Foe));
            assert!(apart(&own, &foe) > 0.2, "{kind:?}: {}", apart(&own, &foe));
        }
        for side in [MarkSide::Own, MarkSide::Foe] {
            for (i, a) in KINDS.iter().enumerate().skip(1) {
                for b in &KINDS[i + 1..] {
                    let d = apart(&shape(*a, side), &shape(*b, side));
                    assert!(d > 0.2, "{side:?} {a:?} {b:?}: {d}");
                }
            }
        }
    }

    /// Marks nearer than `apart` end about that far from each other, none goes further than that from its place,
    /// one that stands alone does not move, and a small step of one is a small step of all.
    #[test]
    fn marks_of_one_side_are_moved_apart() {
        let far = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
        let two = moved_apart(&[(10.0, 10.0), (11.0, 10.0)], 3.0);
        assert_eq!(two, [(9.0, 10.0), (12.0, 10.0)]);
        assert_eq!(moved_apart(&[(5.0, 5.0); 2], 3.0), [(3.5, 5.0), (6.5, 5.0)]);
        let alone = [(0.0, 0.0), (3.0, 0.0), (0.0, 4.0)];
        assert_eq!(moved_apart(&alone, 3.0), alone);
        let crowd: Vec<_> = (0..12)
            .map(|i| (20.0 + (i * 7 % 5) as f32 * 0.6, 20.0 + i as f32 * 0.3))
            .collect();
        let was = moved_apart(&crowd, 3.0);
        for (a, b) in crowd.iter().zip(&was) {
            assert!(far(*a, *b) <= 3.001, "{a:?} to {b:?}");
        }
        let mut step = crowd.clone();
        step[4].0 += 0.05;
        for (a, b) in was.iter().zip(moved_apart(&step, 3.0)) {
            assert!(far(*a, b) < 1.0, "{a:?} jumps to {b:?}");
        }
    }

    /// One walks south through a crowd, past the others in the order: no mark jumps at any step.
    #[test]
    fn no_mark_jumps_when_two_change_their_order() {
        let crowd = |step: u32| {
            let mut all: Vec<(usize, (f32, f32))> = (0..40)
                .map(|i| {
                    (
                        i,
                        (20.0 + (i * 7 % 10) as f32 * 0.9, 20.0 + i as f32 * 0.07),
                    )
                })
                .collect();
            all[4].1.0 += 0.45;
            all[4].1.1 += step as f32 * 0.05;
            all.sort_by(|a, b| a.1.1.total_cmp(&b.1.1));
            let at: Vec<_> = all.iter().map(|a| a.1).collect();
            let place = all.iter().position(|a| a.0 == 4).unwrap();
            let mut drawn = vec![(0.0, 0.0); all.len()];
            for ((i, _), to) in all.iter().zip(moved_apart(&at, 3.0)) {
                drawn[*i] = to;
            }
            (place, drawn)
        };
        let (first, mut was) = crowd(0);
        let mut last = first;
        for step in 1..=60 {
            let (place, now) = crowd(step);
            for (i, (a, b)) in was.iter().zip(&now).enumerate() {
                let far = (a.0 - b.0).hypot(a.1 - b.1);
                assert!(far < 0.6, "step {step}: mark {i} jumps {far} pixels");
            }
            (last, was) = (place, now);
        }
        assert!(last > first + 30, "it passed the others: {first} to {last}");
    }

    /// A unit at the edge of the map keeps its mark when it is moved apart, on the map; one off the map has none.
    #[test]
    fn a_mark_at_the_edge_stays_on_the_map() {
        let look = crate::radar::RadarLook::embedded();
        let mark = |x: f32| Mark {
            at: (x, 50.0),
            kind: MarkKind::Soldier,
            side: MarkSide::Own,
            color: Color(9, 9, 9, 255),
        };
        let mut ui = Ui::new(crate::color::UiConfig::default());
        ui.begin_frame(crate::ui::UiInput::default(), (200, 200), 1.0);
        let content = Rect::new(10.0, 10.0, 100.0, 100.0);
        let all = [mark(10.2), mark(10.4), mark(109.7), mark(109.9), mark(9.5)];
        ui.marks((&look.marks, &look.frame), false, content, |p| p, all);
        ui.end_frame();
        let list = ui.draw_list();
        assert_eq!(list.quad_count(), 4, "all but the one off the map");
        for q in 0..4 {
            let v = list.quad_vertices(q);
            let middle = (v[0].pos[0] + v[2].pos[0]) * 0.5;
            // On whole pixels, so half a pixel over the edge at most.
            assert!((9.5..=110.5).contains(&middle), "mark {q} at {middle}");
        }
    }

    /// The marks of a crowd are drawn apart, structures where they stand.
    #[test]
    fn the_map_draws_a_crowd_apart() {
        let look = crate::radar::RadarLook::embedded();
        let xs = |kind| {
            let mark = |x: f32| Mark {
                at: (x, 50.0),
                kind,
                side: MarkSide::Own,
                color: Color(9, 9, 9, 255),
            };
            let mut ui = Ui::new(crate::color::UiConfig::default());
            ui.begin_frame(crate::ui::UiInput::default(), (200, 200), 1.0);
            let all = [mark(50.0), mark(51.0)];
            let content = Rect::new(0.0, 0.0, 100.0, 100.0);
            ui.marks((&look.marks, &look.frame), false, content, |p| p, all);
            ui.end_frame();
            let list = ui.draw_list();
            [0, 1].map(|q| list.quad_vertices(q)[0].pos[0])
        };
        let [a, b] = xs(MarkKind::Soldier);
        assert_eq!(b - a, 3.0);
        let [a, b] = xs(MarkKind::Structure);
        assert_eq!(b - a, 1.0);
    }

    /// In a crowd the marks lie in a fixed order: structures, vehicles, soldiers; of one kind own under enemy
    /// and north under south, whatever order they come in.
    #[test]
    fn a_crowd_has_one_order() {
        let look = crate::radar::RadarLook::embedded();
        let mark = |kind, side, z: f32, n: u8| Mark {
            at: (50.0, z),
            kind,
            side,
            color: Color(0, 0, n, 255),
        };
        let mut all = vec![
            mark(MarkKind::Structure, MarkSide::Foe, 50.0, 1),
            mark(MarkKind::Vehicle, MarkSide::Own, 40.0, 2),
            mark(MarkKind::Vehicle, MarkSide::Own, 41.0, 3),
            mark(MarkKind::Vehicle, MarkSide::Foe, 39.0, 4),
            mark(MarkKind::Soldier, MarkSide::Own, 40.0, 5),
        ];
        let want: Vec<[u8; 4]> = all
            .iter()
            .map(|m| look.marks.colour(m.kind, m.color).to_array())
            .collect();
        for _ in 0..all.len() {
            all.rotate_left(1);
            let mut ui = Ui::new(crate::color::UiConfig::default());
            ui.begin_frame(crate::ui::UiInput::default(), (200, 200), 1.0);
            let content = Rect::new(0.0, 0.0, 100.0, 100.0);
            ui.marks(
                (&look.marks, &look.frame),
                false,
                content,
                |p| p,
                all.clone(),
            );
            ui.end_frame();
            let list = ui.draw_list();
            let got: Vec<_> = (0..list.quad_count())
                .map(|q| list.quad_vertices(q)[0].color)
                .collect();
            assert_eq!(got, want);
        }
    }
}
