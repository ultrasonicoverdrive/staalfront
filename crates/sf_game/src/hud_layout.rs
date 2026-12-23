//! Where the blocks of the in-game HUD stand (WP11.17i, `docs/rules/hud.md`): a pure function of the
//! window, the UI scale and `hud.ron`. No window, no drawing, so a test can lay the HUD out at any
//! size and click on it. Drawing and the hit test both read these rectangles ([`HudLayout`]); the
//! deck's inside is [`crate::sidebar_layout`].
//!
//! The HUD is a low deck of three blocks and two small clusters: the minimap block bottom left with
//! the selection slot beside it, the build deck bottom right, the resources plate top right, the
//! mission cluster top left and the notice strip top centre. The middle of the bottom edge and both
//! side edges are field.
//!
//! * **Frame.** On a window wider than 16:9 the blocks stand in the centred 16:9 rectangle of the
//!   window's height ([`FrameMode::Centred`]), so the eye travel stays that of a 16:9 screen; the
//!   field still fills the window. [`FrameMode::Edges`] puts them at the window edges.
//! * **Edge band.** Every block keeps `margin` from the frame and never less than the edge-scroll
//!   band from the window, on all four sides, so the camera scrolls at every window edge.
//! * **Metrics.** A frame lower than 900 logical pixels takes the compact metrics.
//! * **Fit.** The HUD is laid out at `min(scale, window_w / 780, window_h / 440)`: a window too small
//!   for the HUD at the chosen UI scale makes the HUD stop growing instead of overlapping.
//! * **Slot.** The selection slot is narrowed to leave 300 logical pixels of open middle; when it
//!   would be under 160 wide there (a large UI scale) it stands over the minimap block instead.

use sf_data::hud_look::{Deck, HudLook, Metrics};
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

/// The minimap block: a strip on top (the dots toggle at its right) and the map under it.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MinimapBlock {
    /// The whole block (a blocking canvas panel).
    pub block: Rect,
    /// The strip on top.
    pub strip: Rect,
    /// The dots toggle, at the right end of the strip.
    pub toggle: Rect,
    /// The square map, centred in the block's width.
    pub map: Rect,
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
    pub tab_gap: f32,
    pub tab_row_gap: f32,
    pub tile: (f32, f32),
    pub tile_gap: f32,
    pub well_h: f32,
    pub bar_h: f32,
    /// Space under the grid besides `pad`.
    pub bottom_extra: f32,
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
            tile_gap: r(deck.tile_gap_px),
            well_h: r(deck.well_height_px),
            bar_h: r(deck.bar_height_px).max(1.0),
            bottom_extra: r(deck.bottom_extra_px),
        }
    }

    /// The width of the grid: eight tiles and seven gaps.
    pub fn grid_w(&self) -> f32 {
        Deck::COLUMNS as f32 * self.tile.0 + (Deck::COLUMNS as f32 - 1.0) * self.tile_gap
    }

    /// The height of the grid: two rows and a gap.
    pub fn grid_h(&self) -> f32 {
        Deck::ROWS as f32 * self.tile.1 + (Deck::ROWS as f32 - 1.0) * self.tile_gap
    }

    /// The width of the deck.
    pub fn width(&self) -> f32 {
        2.0 * self.pad + self.plate.0 + self.rail_to_grid + self.grid_w()
    }

    /// The height of the deck.
    pub fn height(&self) -> f32 {
        2.0 * self.pad + self.tab_h + self.tab_row_gap + self.grid_h() + self.bottom_extra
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
    /// The resources plate: the credits and the power bar.
    pub resources: Rect,
    /// The first line of the mission cluster; further lines go down from it.
    pub mission: Rect,
    /// The first line of the notice strip; further lines go down from it.
    pub notice: Rect,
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
        }
        self
    }

    /// The blocking blocks that stand all the time (the coverage budget counts these).
    pub fn standing_blocks(&self) -> Vec<Rect> {
        let mut v = vec![self.deck, self.resources];
        v.extend(self.minimap.map(|m| m.block));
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
    let margin = r(look.margin_px).max(edge_band_px.ceil());
    let gutter = r(look.gutter_px);

    let parts = DeckParts::of(&metrics.deck, s);
    let deck = Rect::new(
        frame.right() - margin - parts.width(),
        frame.bottom() - margin - parts.height(),
        parts.width(),
        parts.height(),
    );

    let minimap = minimap.then(|| {
        let m = &metrics.minimap;
        let (w, strip, map) = (r(m.width_px), r(m.strip_px), r(m.map_px));
        let block = Rect::new(
            frame.x + margin,
            frame.bottom() - margin - strip - map,
            w,
            strip + map,
        );
        let toggle_size = (r(m.toggle_px.0), r(m.toggle_px.1).min(strip));
        let strip_rect = Rect::new(block.x, block.y, w, strip);
        let pad = ((strip - toggle_size.1) * 0.5).floor().max(0.0);
        MinimapBlock {
            block,
            strip: strip_rect,
            toggle: Rect::new(
                strip_rect.right() - pad - toggle_size.0,
                strip_rect.y + pad,
                toggle_size.0,
                toggle_size.1,
            ),
            map: Rect::new(
                block.x + ((w - map) * 0.5).floor(),
                block.y + strip,
                map,
                map,
            ),
        }
    });

    let mission = Rect::new(
        frame.x + margin,
        frame.y + margin,
        r(metrics.mission.width_px),
        r(metrics.mission.line_px),
    );
    let selection_slot = minimap.map(|m| m.block).map(|m| {
        let x = m.right() + gutter;
        let room = deck.x - r(look.open_middle_min_px) - x;
        let w = r(metrics.slot.width_px).min(room.floor());
        let h = r(metrics.slot.height_px);
        if w >= r(look.slot_min_px) {
            return Rect::new(x, frame.bottom() - margin - h, w, h);
        }
        let bottom = m.y - gutter;
        let h = h.min(bottom - (mission.bottom() + gutter)).max(0.0);
        Rect::new(m.x, bottom - h, m.w, h)
    });

    let resources = {
        let (w, h) = (
            r(metrics.resources.width_px),
            r(metrics.resources.height_px),
        );
        Rect::new(frame.right() - margin - w, frame.y + margin, w, h)
    };
    // The notice strip is centred on the frame, narrowed to the space between the two top clusters.
    let notice = {
        let (lo, hi) = (mission.right() + gutter, resources.x - gutter);
        let w = r(metrics.notice.width_px).min((hi - lo).max(0.0));
        let x = (frame.x + (frame.w - w) * 0.5)
            .round()
            .clamp(lo, (hi - w).max(lo));
        Rect::new(x, frame.y + margin, w, r(metrics.notice.line_px))
    };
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
        resources,
        mission,
        notice,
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
