//! Where the parts of the build deck are (WP11.1, rebuilt for the deck in WP11.17i): the geometry of
//! the deck's inside, the hit test from a click to a tab, a rail plate or an item, and the scrolling
//! of the item grid. Pure functions of the window size, the UI scale and `hud.ron`; no window and
//! no drawing, so a test can lay the deck out at any size and click on it.
//!
//! The deck's place is [`crate::hud_layout`]'s: bottom right, a rail of three plates (Repair, Sell,
//! Loop) on its left, a row of four tabs, a grid of five by two tiles. The credits and the power stand in the
//! top strip; their parts are here too, so drawing and hit test read one layout. Every block keeps out of the edge-scroll band
//! (`input.ron`, `edge_margin`) on all four sides: a cursor is either on a block or in the band,
//! never both (progress item 22).

use sf_data::hud_look::Deck;
use sf_ui::Rect;

use crate::hud_layout::{self, DeckParts, FrameMode, HudLayout};
use crate::repair_mode::ToolMode;
use crate::sidebar::Tab;

/// The rectangles of the deck and the resources, in physical pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// The scale the HUD is laid out at (the UI scale, or less in a small window): sizes of text
    /// and signs follow it.
    pub scale: f32,
    /// The whole deck; it takes every click inside it.
    pub deck: Rect,
    /// The credits and the power, in the top strip; the group takes every click inside it.
    pub resources: Rect,
    /// The credits, left in that group.
    pub money: Rect,
    /// The power bar, right of them.
    pub power: Rect,
    /// The figures beside the bar ("50 / 100").
    pub power_text: Rect,
    /// The line between the credits and the power.
    pub divider: Rect,
    /// The Repair and Sell plates (WP6.6), in [`ToolMode::ALL`] order, top of the rail.
    pub tools: [Rect; 2],
    /// The repeat plate (WP6.10), under the Sell plate.
    pub repeat: Rect,
    /// The four tabs, in [`Tab::ALL`] order.
    pub tabs: [Rect; 4],
    /// The grid of items.
    pub area: Rect,
    /// Size of one item.
    pub tile: (f32, f32),
    /// Space between items: between two columns, between two rows.
    pub gap: (f32, f32),
    /// Items per row.
    pub columns: usize,
    /// Rows of items that fit in the area.
    pub rows_visible: usize,
    /// The parts of the deck, for the tile's foot and bar.
    pub parts: DeckParts,
}

/// What a point on the deck is on.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Hit {
    /// A Repair or Sell plate.
    Tool(ToolMode),
    /// The repeat plate (WP6.10).
    Repeat,
    /// A tab.
    Tab(Tab),
    /// The item with this index in the tab's list (scrolling already taken into account).
    Item(usize),
    /// The deck, but nothing that does anything.
    Chrome,
}

/// Lays the deck out in `screen` (physical pixels) at UI `scale`, in the shipped `hud.ron` and the
/// default frame. `edge_band_px` is the width of the edge-scroll band; no block is nearer to a
/// window edge. `minimap`: the scene has a minimap block.
pub fn layout(screen: Rect, scale: f32, edge_band_px: f32, minimap: bool) -> Layout {
    let hud = hud_layout::layout(
        screen,
        scale,
        hud_layout::shipped_look(),
        edge_band_px,
        FrameMode::default(),
        minimap,
    );
    layout_in(&hud)
}

/// The deck's inside in the HUD layout `hud`.
pub fn layout_in(hud: &HudLayout) -> Layout {
    let p = hud.deck_parts;
    let deck = hud.deck;
    let rail_x = deck.x + p.pad;
    let mut tools = [Rect::default(); 2];
    for (i, tool) in tools.iter_mut().enumerate() {
        *tool = Rect::new(
            rail_x,
            deck.y + p.pad + i as f32 * (p.plate.1 + p.plate_gap),
            p.plate.0,
            p.plate.1,
        );
    }
    let repeat = Rect::new(
        rail_x,
        deck.y + p.pad + 2.0 * (p.plate.1 + p.plate_gap),
        p.plate.0,
        p.plate.1,
    );
    let grid_x = rail_x + p.plate.0 + p.rail_to_grid;
    let tab_w = ((p.grid_w() - 3.0 * p.tab_gap) / 4.0).floor();
    let mut tabs = [Rect::default(); 4];
    for (i, tab) in tabs.iter_mut().enumerate() {
        *tab = Rect::new(
            grid_x + i as f32 * (tab_w + p.tab_gap),
            deck.y + p.pad,
            tab_w,
            p.tab_h,
        );
    }
    let area = Rect::new(
        grid_x,
        deck.y + p.pad + p.tab_h + p.tab_row_gap,
        p.grid_w(),
        p.grid_h(),
    );

    // The credits and the power, from the right: the figures, the bar, its label, the line, the credits.
    // Every part has a place of its own, so a figure that grows moves nothing else.
    let res = hud.resources;
    let t = &hud.metrics.top;
    let r = |v: u16| (f32::from(v) * hud.scale).round();
    let small_gap = (r(t.gap_px) * 0.5).round();
    let (bar_w, bar_h) = (r(t.power_px.0), r(t.power_px.1).max(1.0));
    let figures = r(t.power_figures_px);
    let power_text = Rect::new(res.right() - figures, res.y, figures, res.h);
    let power = Rect::new(
        power_text.x - small_gap - bar_w,
        res.y + ((res.h - bar_h) * 0.5).round(),
        bar_w,
        bar_h,
    );
    let label = r(t.power_label_px);
    let line = hud.scale.round().max(1.0);
    let divider_h = (res.h * 0.75).round();
    let divider = Rect::new(
        power.x - label - r(t.gap_px) - line,
        res.y + ((res.h - divider_h) * 0.5).round(),
        line,
        divider_h,
    );
    let money = Rect::new(
        res.x,
        res.y,
        (divider.x - r(t.gap_px) - res.x).max(0.0),
        res.h,
    );
    Layout {
        scale: hud.scale,
        deck,
        resources: res,
        money,
        power,
        power_text,
        divider,
        tools,
        repeat,
        tabs,
        area,
        tile: p.tile,
        gap: p.tile_gap,
        columns: usize::from(Deck::COLUMNS),
        rows_visible: usize::from(Deck::ROWS),
        parts: p,
    }
}

impl Layout {
    /// The rectangle of the `n`-th visible slot, row by row from the top left of the grid.
    pub fn slot(&self, n: usize) -> Rect {
        let (col, row) = (n % self.columns, n / self.columns);
        Rect::new(
            self.area.x + col as f32 * (self.tile.0 + self.gap.0),
            self.area.y + row as f32 * (self.tile.1 + self.gap.1),
            self.tile.0,
            self.tile.1,
        )
    }

    /// How many items are on the screen at once.
    pub fn visible_slots(&self) -> usize {
        self.columns * self.rows_visible
    }

    /// The scroll mark of a list of `items` whose first shown row is `scroll`: the track, `width`
    /// pixels wide in the deck's padding right of the grid, and the thumb in it, as long as the shown
    /// rows are of all rows. `None` when every row is shown.
    pub fn scroll_mark(&self, scroll: usize, items: usize, width: f32) -> Option<(Rect, Rect)> {
        let rows = items.div_ceil(self.columns.max(1));
        if rows <= self.rows_visible {
            return None;
        }
        let room = self.deck.right() - self.area.right();
        let w = width.round().clamp(1.0, room.max(1.0));
        let x = self.area.right() + ((room - w) * 0.5).floor();
        let track = Rect::new(x, self.area.y, w, self.area.h);
        let row_h = track.h / rows as f32;
        let top = (track.y
            + clamp_scroll(scroll, items, self.columns, self.rows_visible) as f32 * row_h)
            .round();
        let h = (self.rows_visible as f32 * row_h).round();
        let thumb = Rect::new(x, top, w, h.min(track.bottom() - top));
        Some((track, thumb))
    }

    /// What lies at `(x, y)`: `None` outside the deck. `scroll` is the first row shown and
    /// `items` how many items the tab has.
    pub fn hit(&self, x: f32, y: f32, scroll: usize, items: usize) -> Option<Hit> {
        if !self.deck.contains(x, y) {
            return None;
        }
        if self.repeat.contains(x, y) {
            return Some(Hit::Repeat);
        }
        if let Some(i) = self.tools.iter().position(|t| t.contains(x, y)) {
            return Some(Hit::Tool(ToolMode::ALL[i]));
        }
        if let Some(i) = self.tabs.iter().position(|t| t.contains(x, y)) {
            return Some(Hit::Tab(Tab::ALL[i]));
        }
        for n in 0..self.visible_slots() {
            if self.slot(n).contains(x, y) {
                let index = scroll * self.columns + n;
                return Some(if index < items {
                    Hit::Item(index)
                } else {
                    Hit::Chrome
                });
            }
        }
        Some(Hit::Chrome)
    }
}

/// The first row to show so that it stays inside the list: at most `rows - rows_visible`.
pub fn clamp_scroll(scroll: usize, items: usize, columns: usize, rows_visible: usize) -> usize {
    let rows = items.div_ceil(columns.max(1));
    scroll.min(rows.saturating_sub(rows_visible))
}

/// The first row after the wheel moved by `wheel` notches (positive = away from the user = up):
/// one row per movement, whatever its size, kept inside the list.
pub fn scrolled(
    scroll: usize,
    wheel: f32,
    items: usize,
    columns: usize,
    rows_visible: usize,
) -> usize {
    let moved = if wheel > 0.0 {
        scroll.saturating_sub(1)
    } else if wheel < 0.0 {
        scroll + 1
    } else {
        scroll
    };
    clamp_scroll(moved, items, columns, rows_visible)
}

#[cfg(test)]
mod tests;
