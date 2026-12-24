//! Where the blocks of the in-game HUD stand (WP11.17i, `docs/rules/hud.md`): a pure function of the
//! window, the UI scale and `hud.ron`. No window, no drawing, so a test can lay the HUD out at any
//! size and click on it. Drawing and the hit test both read these rectangles ([`HudLayout`]); the
//! deck's inside is [`crate::sidebar_layout`].
//!
//! Three blocks of one height stand on one baseline: the map with the power gauge bottom left, the
//! selection slot beside it and the build deck bottom right. The control groups are mounted on the map
//! block and the credits on the deck (WP11.17m-2). At the top hang a plate in the middle, with the time and
//! the player's units, and the text plates: the alert and the mission text left, the notices under the
//! middle plate. The middle of the bottom edge and both side edges are field.
//!
//! * **Frame.** On a window wider than 16:9 the blocks stand in the centred 16:9 rectangle of the
//!   window's height ([`FrameMode::Centred`]), so the eye travel stays that of a 16:9 screen; the
//!   field still fills the window. [`FrameMode::Edges`] puts them at the window edges.
//! * **Edge band.** Every block keeps `margin` from the frame and never less than the edge-scroll
//!   band from the window, on all four sides, so the camera scrolls at every window edge. The plate at the
//!   top is drawn up to the edge, but the part in the band does not take the pointer.
//! * **Metrics.** A frame lower than 900 logical pixels takes the compact metrics.
//! * **Fit.** The HUD is laid out at `min(scale, window_w / 780, window_h / 440)`: a window too small
//!   for the HUD at the chosen UI scale makes the HUD stop growing instead of overlapping.
//! * **Slot.** The selection slot is narrowed to leave 300 logical pixels of open middle; when it
//!   would be under 260 wide there (a large UI scale) it stands over the map block instead. It is the
//!   room there is: the plate drawn in it is as wide as its content.

use sf_data::hud_look::{Deck, Groups, HudLook, Metrics};
use sf_render::Camera;
use sf_render::camera::DVec2;
use sf_ui::Rect;

/// Where the HUD's frame stands on a window wider than its ratio.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum FrameMode {
    /// The centred rectangle of the HUD's ratio and the window's height.
    #[default]
    Centred,
    /// The whole window.
    Edges,
}

/// The shipped look, read once.
pub fn shipped_look() -> &'static HudLook {
    static LOOK: std::sync::OnceLock<HudLook> = std::sync::OnceLock::new();
    LOOK.get_or_init(HudLook::embedded)
}

/// The map block: the map with the dots toggle over its corner and the power gauge beside it.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MinimapBlock {
    /// The whole block (a blocking canvas panel).
    pub block: Rect,
    /// The dots toggle, over the map's top left corner.
    pub toggle: Rect,
    /// The square map.
    pub map: Rect,
    /// The power gauge, as high as the map.
    pub gauge: Rect,
    /// The control groups on top of the block: what shows of their mount (it takes the pointer), and
    /// its cells.
    pub groups: Rect,
    pub cells: [Rect; Groups::CELLS as usize],
}

/// The sizes of the deck's parts in physical pixels, each rounded on its own, so the deck is exactly
/// the sum of them at any scale.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct DeckParts {
    pub pad: f32,
    pub plate: (f32, f32),
    pub plate_gap: f32,
    pub rail_to_grid: f32,
    pub tab_h: f32,
    /// Between two tabs.
    pub tab_gap: f32,
    pub tab_row_gap: f32,
    pub tile: (f32, f32),
    /// Between two columns and between two rows.
    pub tile_gap: (f32, f32),
    /// The strip with a tile's name.
    pub strip_h: f32,
    /// Room right of the grid for the scroll mark.
    pub scroll_lane: f32,
    pub bar_h: f32,
}

impl DeckParts {
    /// The parts of `deck` at `scale`.
    pub fn of(deck: &Deck, scale: f32) -> DeckParts {
        let r = |v: u16| (f32::from(v) * scale).round();
        DeckParts {
            pad: r(deck.pad_px),
            plate: (r(deck.rail_plate_px.0), r(deck.rail_plate_px.1)),
            plate_gap: r(deck.rail_gap_px),
            rail_to_grid: r(deck.rail_to_grid_px),
            tab_h: r(deck.tab_height_px),
            tab_gap: r(deck.tab_gap_px),
            tab_row_gap: r(deck.tab_row_gap_px),
            tile: (r(deck.tile_px.0), r(deck.tile_px.1)),
            tile_gap: (r(deck.tile_gap_px.0), r(deck.tile_gap_px.1)),
            strip_h: r(deck.strip_px),
            scroll_lane: r(deck.scroll_lane_px),
            bar_h: r(deck.bar_height_px).max(1.0),
        }
    }

    /// The width of the grid: five tiles and four gaps.
    pub fn grid_w(&self) -> f32 {
        Deck::COLUMNS as f32 * self.tile.0 + (Deck::COLUMNS as f32 - 1.0) * self.tile_gap.0
    }

    /// The height of the grid: two rows and a gap.
    pub fn grid_h(&self) -> f32 {
        Deck::ROWS as f32 * self.tile.1 + (Deck::ROWS as f32 - 1.0) * self.tile_gap.1
    }

    /// The width of the deck.
    pub fn width(&self) -> f32 {
        2.0 * self.pad + self.plate.0 + self.rail_to_grid + self.grid_w() + self.scroll_lane
    }

    /// The height of the deck.
    pub fn height(&self) -> f32 {
        2.0 * self.pad + self.tab_h + self.tab_row_gap + self.grid_h()
    }
}

/// The blocks of the HUD in physical pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct HudLayout {
    /// The whole window.
    pub window: Rect,
    /// The scale the HUD is laid out at: the UI scale, or less when the window is too small for it.
    pub scale: f32,
    /// The compact metrics are in use.
    pub compact: bool,
    /// The HUD frame; every block lies inside it.
    pub frame: Rect,
    /// The distance of a block from the frame: at least the edge band.
    pub margin: f32,
    /// The metrics in use, logical pixels.
    pub metrics: Metrics,
    /// The minimap block; `None` in a scene without a minimap.
    pub minimap: Option<MinimapBlock>,
    /// The selection slot, beside the minimap block or, without room there, over it; `None` without
    /// a minimap.
    pub selection_slot: Option<Rect>,
    /// The build deck.
    pub deck: Rect,
    /// The parts of the deck at [`HudLayout::scale`].
    pub deck_parts: DeckParts,
    /// The credits, on top of the deck: what shows of their mount; it takes the pointer. Without a deck
    /// they stand on the frame's margin.
    pub credits: Rect,
    /// The plate with the time and the units, in the middle of the frame's upper edge. Under the edge band
    /// it takes the pointer ([`HudLayout::centre_hit`]).
    pub centre: Rect,
    /// The first row of the alert and the mission text; further rows go down from it. It takes no
    /// pointer.
    pub mission: Rect,
    /// The first row of the notices, under the plate in the middle; further rows go down from it.
    pub notice: Rect,
    /// How far left and right a notice may reach that is wider than its row: clear of the mission text.
    pub notice_room: (f32, f32),
    /// The part of the window the player plays in: the window less the deck's height at the bottom
    /// (the whole window when no deck is drawn, [`HudLayout::with_deck`]).
    pub play: Rect,
}

impl HudLayout {
    /// This layout for a frame that draws the build deck, or one that does not (the crowd scene, a
    /// replay): without a deck the player plays in the whole window.
    pub fn with_deck(mut self, drawn: bool) -> HudLayout {
        if !drawn {
            self.play = self.window;
            self.credits.y = self.deck.bottom() - self.credits.h;
        }
        self
    }

    /// The part of [`HudLayout::centre`] that takes the pointer: all of it but the edge band.
    pub fn centre_hit(&self, edge_band_px: f32) -> Rect {
        let c = self.centre;
        let top = c.y.max(self.window.y + edge_band_px.ceil());
        Rect::new(c.x, top, c.w, (c.bottom() - top).max(0.0))
    }

    /// The blocks, mounts and plates that stand all the time (the coverage budget counts these and one row
    /// of mission text).
    pub fn standing_blocks(&self) -> Vec<Rect> {
        let mut v = vec![self.deck, self.credits, self.centre];
        v.extend(self.minimap.iter().flat_map(|m| [m.block, m.groups]));
        v.extend(self.selection_slot);
        v
    }
}

/// Lays the HUD out in `window` (physical pixels, at the origin) at UI `scale`. `edge_band_px` is
/// the width of the edge-scroll band; no block comes nearer to a window edge. `minimap`: the scene
/// has a minimap block (and with it a selection slot beside it).
pub fn layout(
    window: Rect,
    scale: f32,
    look: &HudLook,
    edge_band_px: f32,
    frame_mode: FrameMode,
    minimap: bool,
) -> HudLayout {
    let (fit_w, fit_h) = (f32::from(look.fit_min_px.0), f32::from(look.fit_min_px.1));
    let s = scale
        .min(window.w / fit_w)
        .min(window.h / fit_h)
        .max(1.0e-3);
    let r = |v: u16| (f32::from(v) * s).round();

    // The frame: the window, or on a wider window the centred rectangle of the HUD's ratio.
    let (ratio_w, ratio_h) = (f32::from(look.frame_ratio.0), f32::from(look.frame_ratio.1));
    let frame = if frame_mode == FrameMode::Centred && window.w * ratio_h > window.h * ratio_w {
        let w = (window.h * ratio_w / ratio_h).round();
        Rect::new(
            window.x + ((window.w - w) * 0.5).round(),
            window.y,
            w,
            window.h,
        )
    } else {
        window
    };
    let compact = frame.h / s < f32::from(look.compact_below_px);
    let metrics = *look.metrics(frame.h / s);
    let band = edge_band_px.ceil();
    let margin = r(metrics.margin_px).max(band);
    let gutter = r(look.gutter_px);

    let parts = DeckParts::of(&metrics.deck, s);
    let deck = Rect::new(
        frame.right() - margin - parts.width(),
        frame.bottom() - margin - parts.height(),
        parts.width(),
        parts.height(),
    );

    // One height for every block: the deck's, whose parts round one by one.
    let height = deck.h;

    let minimap = minimap.then(|| {
        let (m, g) = (&metrics.minimap, &metrics.groups);
        let pad = r(m.pad_px);
        let side = r(m.map_px).min(height - 2.0 * pad);
        let map = Rect::new(frame.x + margin + pad, deck.y + pad, side, side);
        let gauge = Rect::new(map.right() + r(m.gauge_gap_px), map.y, r(m.gauge_px), side);
        let left = frame.x + margin;
        let block = Rect::new(left, deck.y, gauge.right() + pad - left, height);
        let at = r(m.toggle_at_px);
        let (w, h) = (r(g.size_px.0), r(g.size_px.1));
        let groups = Rect::new(block.x + r(g.side_px), block.y - h, w, h);
        let (px, py, gap) = (r(g.pad_px.0), r(g.pad_px.1), r(g.gap_px));
        // Whole pixels, so the cells are not all as wide; their edges never overlap.
        let step = (w - 2.0 * px + gap) / f32::from(Groups::CELLS);
        let cells = std::array::from_fn(|i| {
            let x0 = (i as f32 * step).round();
            let x1 = ((i + 1) as f32 * step).round() - gap;
            Rect::new(groups.x + px + x0, groups.y + py, x1 - x0, h - py)
        });
        MinimapBlock {
            block,
            toggle: Rect::new(map.x + at, map.y + at, r(m.toggle_px.0), r(m.toggle_px.1)),
            map,
            gauge,
            groups,
            cells,
        }
    });
    let credits = {
        let c = &metrics.credits;
        let (w, h) = (r(c.size_px.0), r(c.size_px.1));
        Rect::new(deck.right() - r(c.side_px) - w, deck.y - h, w, h)
    };

    // The top: the plate in the middle of the frame, the texts at its left.
    let centre = {
        let (w, h) = (r(metrics.centre.size_px.0), r(metrics.centre.size_px.1));
        Rect::new((frame.x + (frame.w - w) * 0.5).round(), frame.y, w, h)
    };
    // On a narrow window the mission text is narrower: it never reaches the plate.
    let mission = {
        let (x, y) = (frame.x + margin, frame.y + margin);
        let w = r(metrics.mission.width_px).min((centre.x - gutter - x).max(0.0));
        Rect::new(x, y, w, r(metrics.mission.line_px))
    };
    // The notices are centred under it, but clear of the mission text.
    let notice_room = (mission.right() + gutter, frame.right() - margin);
    let notice = {
        let (lo, most) = notice_room;
        let w = r(metrics.notice.width_px).min((most - lo).max(0.0));
        let x = (frame.x + (frame.w - w) * 0.5).round();
        let y = centre.bottom() + r(metrics.notice.gap_px);
        Rect::new(
            x.clamp(lo, (most - w).max(lo)),
            y,
            w,
            r(metrics.notice.line_px),
        )
    };

    let selection_slot = minimap.map(|b| {
        let m = b.block;
        let x = m.right() + gutter;
        let room = deck.x - r(look.open_middle_min_px) - x;
        let w = r(metrics.slot.width_px).min(room.floor());
        if w >= r(look.slot_min_px) {
            return Rect::new(x, m.y, w, height);
        }
        let bottom = b.groups.y - gutter;
        let h = height.min(bottom - (mission.bottom() + gutter)).max(0.0);
        let w = r(metrics.slot.over_map_px).min((frame.right() - margin - m.x).max(0.0));
        Rect::new(m.x, bottom - h, w, h)
    });
    let play = Rect::new(window.x, window.y, window.w, (deck.y - window.y).max(0.0));

    HudLayout {
        window,
        scale: s,
        compact,
        frame,
        margin,
        metrics,
        minimap,
        selection_slot,
        deck,
        deck_parts: parts,
        credits,
        centre,
        mission,
        notice,
        notice_room,
        play,
    }
}

/// The camera focus that puts `target` (a ground point, the camera's own units) in the middle of
/// `play` instead of the middle of the window: `target` less the ground distance between the two
/// centres. Without a ground point under a centre (the camera looks at the sky) it is `target`.
///
/// The offset is measured on the terrain under the view as it is, so it is exact on flat ground; on
/// hills the target lands off the middle by what the height differs, some metres, and while the
/// minimap is dragged that error changes with the ground under the view.
pub fn focus_for(camera: &Camera, target: DVec2, play: Rect, window: Rect) -> DVec2 {
    let centre = |r: Rect| DVec2::new(f64::from(r.x + r.w * 0.5), f64::from(r.y + r.h * 0.5));
    match (
        camera.ground_point(centre(play)),
        camera.ground_point(centre(window)),
    ) {
        (Some(p), Some(w)) => target - (p - w),
        _ => target,
    }
}

#[cfg(test)]
mod tests;
