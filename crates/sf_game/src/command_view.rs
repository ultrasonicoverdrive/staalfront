//! The command buttons, drawn (WP11.17m-5): where they stand in the selection plate, a button with its sign,
//! name and key, and the tooltip over the plate. What they are is [`crate::command_bar`], the sizes and words
//! are `hud.ron` (`panel.commands`, `words.commands`), the paint is that of the deck's rail.

use sf_data::hud_look::Commands as Sizes;
use sf_ui::{Cut, Rect, Ui};

use crate::command_bar::{CommandBar, CommandButton, CommandItem, short_key, tooltip_lines};
use crate::hud_material::{measure, middle, shipped as material, stamp, write_flat};
use crate::sidebar_view::{button_plate, draw_foot, shipped_look as sidebar_look};

/// Where the buttons of a plate stand: rows of equal cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    cell: (f32, f32),
    columns: usize,
    rows: usize,
    gap: f32,
}

impl Grid {
    /// The buttons of `bar` in `room` pixels, at their largest `size` or narrower; `None` when they would be
    /// narrower than the least.
    pub fn new(
        bar: &CommandBar,
        size: (u16, u16),
        room: f32,
        sizes: &Sizes,
        scale: f32,
    ) -> Option<Grid> {
        let px = |v: u16| (f32::from(v) * scale).round();
        let columns = match bar.factory {
            true => CommandButton::FACTORY.len(),
            false => usize::from(Sizes::COLUMNS),
        };
        let gap = px(sizes.gap_px);
        let widest = ((room - (columns - 1) as f32 * gap) / columns as f32).floor();
        let w = px(size.0).min(widest);
        (w >= px(sizes.min_width_px)).then(|| Grid {
            cell: (w, px(size.1)),
            columns,
            rows: bar.items.len().div_ceil(columns),
            gap,
        })
    }

    pub fn width(&self) -> f32 {
        self.columns as f32 * (self.cell.0 + self.gap) - self.gap
    }

    pub fn height(&self) -> f32 {
        self.rows as f32 * (self.cell.1 + self.gap) - self.gap
    }

    /// Button `i` when the first stands at `at`.
    fn place(&self, i: usize, at: (f32, f32)) -> Rect {
        let (row, column) = (i / self.columns, i % self.columns);
        Rect::new(
            at.0 + column as f32 * (self.cell.0 + self.gap),
            at.1 + row as f32 * (self.cell.1 + self.gap),
            self.cell.0,
            self.cell.1,
        )
    }
}

/// Draws the buttons with the first at `at`; their places, in the order of the bar.
pub fn draw(
    ui: &mut Ui,
    bar: &CommandBar,
    grid: &Grid,
    at: (f32, f32),
    sizes: &Sizes,
    scale: f32,
    cursor: Option<(f32, f32)>,
) -> Vec<Rect> {
    let words = &crate::hud_layout::shipped_look().words.commands;
    let px = |v: u16| f32::from(v) * scale;
    let label_px = px(sizes.label_px);
    let inset = px(sizes.inset_px).round();
    let sign = px(sizes.sign_px).round();
    // All the names or none: a row in which one lacks its name looks broken.
    let named = bar.items.iter().all(|item| {
        let (w, h) = measure(ui, &item.what.word(words).name, label_px);
        w + 2.0 * inset <= grid.cell.0
            && sign + px(sizes.sign_gap_px).round() + h + inset <= grid.cell.1
    });
    let places: Vec<Rect> = (0..bar.items.len()).map(|i| grid.place(i, at)).collect();
    for (item, &rect) in bar.items.iter().zip(&places) {
        let over = cursor.is_some_and(|(x, y)| rect.contains(x, y));
        let name = named.then(|| item.what.word(words).name.as_str());
        draw_button(ui, item, rect, name, sizes, scale, over);
    }
    places
}

/// One button: its sign over its name, its key in the upper right corner. The sign moves aside for a wide
/// key; a key that has no place beside it is in the tooltip alone.
fn draw_button(
    ui: &mut Ui,
    item: &CommandItem,
    rect: Rect,
    name: Option<&str>,
    sizes: &Sizes,
    scale: f32,
    over: bool,
) {
    let m = material();
    let px = |v: u16| f32::from(v) * scale;
    let (label_px, key_px) = (px(sizes.label_px), px(sizes.key_px));
    let (inset, gap) = (px(sizes.inset_px).round(), px(sizes.sign_gap_px).round());
    let sign = px(sizes.sign_px).round();
    let (mark, key) = (ui.mark(), item.what as u64);
    let state = (item.live, item.aiming);
    let ink = button_plate(ui, ("command", key), rect, state, over);

    let label = name.map(|n| (n, measure(ui, n, label_px)));
    let block = sign + label.map_or(0.0, |(_, (_, h))| gap + h);
    let key = item.key.as_deref().map(short_key);
    let key_w = key.map_or(0.0, |k| measure(ui, k, key_px).0);
    // One without a key keeps the height of one, so the signs and names of a row are level.
    let key_h = measure(ui, "0", key_px).1;
    let top = ((rect.h - block) * 0.5)
        .max(key_h.min(rect.h - block - inset))
        .max(0.0);
    let key_x = rect.right() - inset - key_w;
    let mut x = rect.x + (rect.w - sign) * 0.5;
    let mut key_fits = key_x >= rect.x + inset;
    if key.is_some() && top + 1.0 < key_h {
        let aside = x.min(key_x - sign - (inset * 0.5).round());
        key_fits &= aside >= rect.x + 1.0;
        x = if key_fits { aside } else { x };
    }
    let at = Rect::new(x.round(), (rect.y + top).round(), sign, sign);
    // One that is off lies flat: no dark line under its sign.
    match item.live {
        true => stamp(ui, item.what.sign(), at, ink),
        false => ui.sign(item.what.sign(), at, ink),
    }
    // The words stand on the button's own dark ground: written once.
    if let Some((name, size)) = label {
        let row = Rect::new(rect.x, at.bottom() + gap, rect.w, size.1);
        let x = rect.x + (rect.w - size.0) * 0.5;
        write_flat(ui, middle(row, x, size), name, label_px, ink);
    }
    if let Some(key) = key.filter(|_| key_fits) {
        // In the lightest corner of the button: the second ink would not read there. It is less than the name by its
        // size and place.
        let ink = if item.live { m.ink.bone } else { m.ink.off };
        let row = Rect::new(key_x, rect.y + (inset * 0.5).round(), key_w, key_h);
        write_flat(ui, middle(row, key_x, (key_w, key_h)), key, key_px, ink);
    }
    // The one bright line: the next click is for this button.
    if item.aiming {
        draw_foot(ui, rect.inset(scale.round().max(1.0)), scale);
    }
    if item.live {
        crate::hud_motion::press(ui, ("command press", key), rect, mark, scale);
    }
}

/// The tooltip of `item`, whose button is at `button`, over `plate` and inside its sides where it is not
/// wider: it covers neither the buttons nor the map.
pub fn tooltip(ui: &mut Ui, item: &CommandItem, button: Rect, plate: Rect, scale: f32) {
    let (m, look) = (material(), sidebar_look());
    let words = &crate::hud_layout::shipped_look().words.commands;
    let px = |v: u16| f32::from(v) * scale;
    let pad = px(look.tip_pad_px).round();
    let rows: Vec<_> = tooltip_lines(item, words)
        .into_iter()
        .zip([
            (look.tip_title_px, m.ink.bone),
            // How the same is done, or why it is off; then what is set.
            (
                look.tip_text_px,
                if item.live { m.ink.dim } else { m.ink.rust },
            ),
            (look.tip_text_px, m.ink.dim),
        ])
        .map(|(text, (size, ink))| {
            let (w, h) = measure(ui, &text, px(size));
            (text, px(size), ink, w, h.ceil())
        })
        .collect();
    let w = rows.iter().map(|r| r.3).fold(0.0, f32::max).ceil() + 2.0 * pad;
    let h = rows.iter().map(|r| r.4).sum::<f32>() + 2.0 * pad;
    let x = (button.center().0 - w * 0.5)
        .min(plate.right() - w)
        .max(plate.x)
        .round();
    let y = (plate.y - px(look.tip_gap_px) - h).max(0.0).round();
    ui.painted(Rect::new(x, y, w, h), &m.tooltip, Cut::None);
    let mut line = y + pad;
    for (text, size, ink, _, h) in rows {
        write_flat(ui, (x + pad, line), &text, size, ink);
        line += h;
    }
}
