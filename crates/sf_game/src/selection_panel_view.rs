//! The selection slot's panel, drawn (WP11.17i part two): one picture, name, health bar and state; a
//! factory's queue as small tiles; a group as pictures with counts. The model is
//! [`crate::selection_panel`]; the numbers are `production_look.ron` (`selection`, `panel`) and the
//! picture and the tile are the build deck's (`hud.ron`). The pictures are the deck's own atlas blocks
//! ([`crate::sidebar_pictures`]): no file is read and nothing is uploaded here.
//!
//! [`draw`] makes the plate as high as its parts need, on the lower edge of the area it is given, or
//! returns `false` when the parts do not fit: the caller then draws the plain text readout
//! ([`crate::production_view::rows`]), which counts what it leaves out, so nothing goes without a word.
//! A picture gives way first (the text keeps the whole width), then the second row of a group.

use sf_data::production_look::ProductionLook;
use sf_sim::Kind;
use sf_ui::{Color, Face, Rect, Ui};

use crate::production_view::{self, Line, Part, Tone};
use crate::selection_panel::{self, Group, One, Panel, Tile};
use crate::sidebar_pictures::{self, Pictures};

/// Everything [`draw`] needs besides the model and the room.
pub struct Draw<'a> {
    pub look: &'a ProductionLook,
    /// The HUD's scale.
    pub scale: f32,
    /// The deck's picture well and tile at this scale (`DeckParts`), physical pixels.
    pub well: (f32, f32),
    pub tile: (f32, f32),
    /// The deck's strip under the well in which a tile's small texts stand.
    pub bar_h: f32,
    pub pictures: Option<Pictures<'a>>,
    /// The readout lines of the factory besides its status and queue: the rally cell and the next unit.
    pub lines: &'a [Line],
    /// The words of the group's header ("3 selected").
    pub selected_word: &'a str,
}

fn c(v: (u8, u8, u8, u8)) -> Color {
    Color(v.0, v.1, v.2, v.3)
}

fn px(d: &Draw, v: u16) -> f32 {
    (f32::from(v) * d.scale).round()
}

/// The colour of a health bar at `permille`.
pub fn health_colour(look: &ProductionLook, permille: u16) -> (u8, u8, u8, u8) {
    let s = &look.selection;
    if permille < s.low_permille {
        s.low
    } else if permille < s.mid_permille {
        s.mid
    } else {
        s.good
    }
}

/// Draws `panel` on the lower edge of `area`; `false` when it does not fit (nothing is drawn then).
pub fn draw(ui: &mut Ui, panel: &Panel, area: Rect, d: &Draw) -> bool {
    match panel {
        Panel::One(one) => draw_one(ui, one, area, d),
        Panel::Group(group) => draw_group(ui, group, area, d),
    }
}

/// A picture of `kind` in `rect`: the deck's picture, or a dark well with the name when the role has none.
fn picture(ui: &mut Ui, rect: Rect, kind: Kind, name: &str, d: &Draw) {
    let sprite = d
        .pictures
        .and_then(|p| p.set.sprite(kind).map(|s| (s, p.tint)));
    match sprite {
        Some((sprite, tint)) => sidebar_pictures::draw(ui, rect, sprite, tint),
        None => {
            ui.fill(rect, c(d.look.selection.back));
            let size = px(d, d.look.selection.small_px);
            let text = ui.shorten(
                name,
                size,
                rect.w - 2.0 * px(d, d.look.selection.text_pad_px),
            );
            let (w, h) = ui.measure_px(&text, size);
            let body = ui.theme().text.body;
            ui.text_px_at(
                rect.x + (rect.w - w) * 0.5,
                rect.y + (rect.h - h) * 0.5,
                &text,
                size,
                body,
            );
        }
    }
}

/// A health bar of `permille` in `rect`.
fn bar(ui: &mut Ui, rect: Rect, permille: u16, d: &Draw) {
    ui.fill(rect, c(d.look.selection.back));
    let w = (rect.w * f32::from(permille) / 1000.0).round().min(rect.w);
    let w = if permille > 0 { w.max(1.0) } else { 0.0 };
    ui.fill(
        Rect::new(rect.x, rect.y, w, rect.h),
        c(health_colour(d.look, permille)),
    );
}

/// The readout lines of a single thing: the tag, the state, the factory's status, its rally and next.
fn one_lines(one: &One, d: &Draw) -> Vec<Line> {
    let mut lines = Vec::new();
    if let Some(tag) = &one.tag {
        lines.push(Line::new(Part::Status, tag.clone(), Tone::Plain));
    }
    if let Some(enemy) = &one.enemy {
        lines.push(Line::new(Part::Status, enemy.clone(), Tone::Warn));
    }
    if let Some(state) = &one.state {
        lines.push(Line::new(Part::Status, state.clone(), Tone::Plain));
    }
    if let Some(q) = &one.queue {
        lines.push(q.status.clone());
    }
    lines.extend(d.lines.iter().filter(|l| l.part == Part::Foot).cloned());
    lines
}

/// How a single thing's plate is laid out.
struct OnePlan {
    /// The picture stands left of the text.
    with_picture: bool,
    rows: Vec<production_view::Row>,
    rows_h: f32,
    head: f32,
    total: f32,
}

fn plan_one(ui: &Ui, one: &One, area: Rect, d: &Draw) -> Option<OnePlan> {
    let (p, s) = (&d.look.panel, &d.look.selection);
    let pad = px(d, p.pad_px);
    let half = (pad * 0.5).round();
    let gap = px(d, s.gap_px);
    let bar_gap = (gap * 0.5).round();
    let row = px(d, p.line_px);
    let bar_h = px(d, s.bar_height_px).max(1.0);
    let lines = one_lines(one, d);
    let tiles = one.queue.as_ref().filter(|q| !q.tiles.is_empty());
    let head = half
        + row
        + if one.health.is_some() {
            bar_gap + bar_h
        } else {
            0.0
        };
    let tiles_h = if tiles.is_some() {
        bar_gap + tile_h(d) + half
    } else {
        0.0
    };
    for with_picture in [true, false] {
        let left = if with_picture { d.well.0 + gap } else { 0.0 };
        let tw = area.w - 2.0 * pad - left;
        if tw <= 0.0 {
            continue;
        }
        let room = area.h - head - tiles_h;
        let (rows, rows_h) = if lines.is_empty() {
            (Vec::new(), 0.0)
        } else {
            let rows =
                production_view::rows(ui, None, &lines, d.look, (tw + 2.0 * pad, room), d.scale);
            // `rows` counts what does not fit in its last row; the plate needs at least its rows.
            let h = production_view::rows_height(rows.len(), d.look, d.scale);
            // Rows that only count what did not fit ("+3 more") are no readout: the plain text
            // readout, which has the whole slot, is better then.
            let counted = rows
                .iter()
                .any(|r| r.len() == 1 && r[0].0.starts_with('+') && r[0].0.ends_with(" more"));
            if rows.is_empty() || h > room || counted {
                continue;
            }
            (rows, h)
        };
        let mut total = head + rows_h + tiles_h;
        if with_picture {
            total = total.max(2.0 * half + d.well.1);
        }
        if total > area.h {
            continue;
        }
        return Some(OnePlan {
            with_picture,
            rows,
            rows_h,
            head,
            total,
        });
    }
    None
}

fn draw_one(ui: &mut Ui, one: &One, area: Rect, d: &Draw) -> bool {
    let Some(plan) = plan_one(ui, one, area, d) else {
        return false;
    };
    let (p, s) = (&d.look.panel, &d.look.selection);
    let pad = px(d, p.pad_px);
    let half = (pad * 0.5).round();
    let gap = px(d, s.gap_px);
    let bar_gap = (gap * 0.5).round();
    let row = px(d, p.line_px);
    let bar_h = px(d, s.bar_height_px).max(1.0);
    let plate = Rect::new(area.x, area.bottom() - plan.total, area.w, plan.total);
    ui.panel_rect(plate);
    let left = if plan.with_picture {
        d.well.0 + gap
    } else {
        0.0
    };
    let (tx, tw) = (plate.x + pad + left, plate.w - 2.0 * pad - left);
    if plan.with_picture {
        let rect = Rect::new(plate.x + pad, plate.y + half, d.well.0, d.well.1);
        picture(ui, rect, one.kind, &one.name, d);
    }
    // The name left, the health numbers right.
    let small = px(d, s.small_px);
    let hp_text = one.health.map(|(hp, max)| format!("{hp} / {max}"));
    let hp_w = hp_text.as_ref().map_or(0.0, |t| ui.measure_px(t, small).0);
    let name_px = px(d, s.name_px);
    let room = tw - if hp_w > 0.0 { hp_w + gap } else { 0.0 };
    let name = ui.shorten_in(Face::Display, &one.name, name_px, room.max(0.0));
    let (_, name_h) = ui.measure_face(Face::Display, &name, name_px, 0.0);
    let colour = match one.enemy {
        Some(_) => c(s.enemy),
        None => ui.theme().text.heading,
    };
    ui.text_face_at(
        Face::Display,
        (tx, (plate.y + half + (row - name_h) * 0.5).round()),
        &name,
        name_px,
        colour,
        0.0,
    );
    if let (Some(text), Some((hp, max))) = (&hp_text, one.health) {
        let (_, h) = ui.measure_px(text, small);
        let body = ui.theme().text.body;
        ui.text_px_at(
            tx + tw - hp_w,
            (plate.y + half + (row - h) * 0.5).round(),
            text,
            small,
            body,
        );
        let at = Rect::new(tx, plate.y + half + row + bar_gap, tw, bar_h);
        bar(
            ui,
            at,
            selection_panel::permille(u64::from(hp), u64::from(max)),
            d,
        );
    }
    if !plan.rows.is_empty() {
        let rect = Rect::new(tx - pad, plate.y + plan.head, tw + 2.0 * pad, plan.rows_h);
        production_view::draw_rows(ui, &plan.rows, d.look, rect, d.scale);
    }
    if let Some(q) = one.queue.as_ref().filter(|q| !q.tiles.is_empty()) {
        let y = plate.bottom() - half - tile_h(d);
        draw_tiles(ui, &q.tiles, Rect::new(tx, y, tw, tile_h(d)), gap, d);
    }
    true
}

/// The height of a queue tile: the picture and the progress bar under it.
fn tile_h(d: &Draw) -> f32 {
    d.well.1 + d.bar_h
}

/// A small text on a chip in the corner of `well`: `right` = the lower right corner, else the upper left.
fn chip(ui: &mut Ui, well: Rect, text: &str, right: bool, d: &Draw) {
    let s = &d.look.selection;
    let small = px(d, s.small_px);
    let tp = px(d, s.text_pad_px);
    let (w, h) = ui.measure_px(text, small);
    let (cw, ch) = (w + 2.0 * tp, h + tp);
    let at = if right {
        Rect::new(well.right() - cw, well.bottom() - ch, cw, ch)
    } else {
        Rect::new(well.x, well.y, cw, ch)
    };
    ui.fill(at, c(s.chip));
    let body = ui.theme().text.body;
    ui.text_px_at(at.x + tp, at.y + tp * 0.5, text, small, body);
}

/// The queue as small tiles from `at.x`, as many as `at.w` holds: the picture, the item's number at its
/// upper left, and for the front one its percent at the lower right and the progress bar under it (the
/// waiting colour while the factory waits). The last place says how many items are left.
fn draw_tiles(ui: &mut Ui, tiles: &[Tile], at: Rect, gap: f32, d: &Draw) {
    let fit = (((at.w + gap) / (d.tile.0 + gap)).floor() as usize).max(1);
    let (shown, left) = if tiles.len() > fit {
        (fit - 1, tiles.len() - (fit - 1))
    } else {
        (tiles.len(), 0)
    };
    let s = &d.look.selection;
    for (i, tile) in tiles.iter().take(shown).enumerate() {
        let x = at.x + i as f32 * (d.tile.0 + gap);
        let well = Rect::new(x, at.y, d.tile.0, d.well.1);
        picture(ui, well, tile.kind, &tile.name, d);
        chip(ui, well, &(i + 1).to_string(), false, d);
        let b = Rect::new(x, well.bottom(), d.tile.0, d.bar_h);
        ui.fill(b, c(d.look.bar.back));
        if let Some(permille) = tile.permille {
            chip(ui, well, &format!("{}%", permille / 10), true, d);
            let fill = if tile.waits {
                d.look.waiting
            } else {
                d.look.bar.fill
            };
            let w = (b.w * f32::from(permille) / 1000.0).round();
            ui.fill(Rect::new(b.x, b.y, w, b.h), c(fill));
        }
    }
    if left > 0 {
        let x = at.x + shown as f32 * (d.tile.0 + gap);
        let rect = Rect::new(x, at.y, d.tile.0, tile_h(d));
        ui.fill(rect, c(s.back));
        let text = format!("+{left}");
        let size = px(d, s.name_px);
        let (w, h) = ui.measure_px(&text, size);
        let body = ui.theme().text.body;
        ui.text_px_at(
            x + (rect.w - w) * 0.5,
            (rect.y + (rect.h - h) * 0.5).round(),
            &text,
            size,
            body,
        );
    }
}

fn plan_group(group: &Group, area: Rect, d: &Draw) -> Option<(usize, usize, f32)> {
    let (p, s) = (&d.look.panel, &d.look.selection);
    let pad = px(d, p.pad_px);
    let half = (pad * 0.5).round();
    let gap = px(d, s.gap_px);
    let bar_gap = (gap * 0.5).round();
    let row = px(d, p.line_px);
    let cell_h = d.well.1 + bar_gap + px(d, s.bar_height_px).max(1.0);
    let cols = ((area.w - 2.0 * pad + gap) / (d.well.0 + gap)).floor() as usize;
    if cols < 2 {
        return None;
    }
    for rows in [2usize, 1] {
        let total = 2.0 * half + row + rows as f32 * cell_h + (rows - 1) as f32 * gap;
        if total > area.h {
            continue;
        }
        // One row is enough while every kind has its place.
        let rows = if group.entries.len() <= cols { 1 } else { rows };
        let total = 2.0 * half + row + rows as f32 * cell_h + (rows - 1) as f32 * gap;
        return Some((cols, rows, total));
    }
    None
}

fn draw_group(ui: &mut Ui, group: &Group, area: Rect, d: &Draw) -> bool {
    let Some((cols, rows, total)) = plan_group(group, area, d) else {
        return false;
    };
    let (p, s) = (&d.look.panel, &d.look.selection);
    let pad = px(d, p.pad_px);
    let half = (pad * 0.5).round();
    let gap = px(d, s.gap_px);
    let bar_gap = (gap * 0.5).round();
    let row = px(d, p.line_px);
    let bar_h = px(d, s.bar_height_px).max(1.0);
    let plate = Rect::new(area.x, area.bottom() - total, area.w, total);
    ui.panel_rect(plate);
    // The header: "5 selected".
    let header = format!("{} {}", group.total, d.selected_word);
    let size = px(d, p.text_px);
    let header = ui.shorten(&header, size, plate.w - 2.0 * pad);
    let (_, h) = ui.measure_px(&header, size);
    let body = ui.theme().text.body;
    ui.text_px_at(
        plate.x + pad,
        (plate.y + half + (row - h) * 0.5).round(),
        &header,
        size,
        body,
    );
    // The kinds in reading order; when they do not all have a place the last one stands for the rest.
    let cap = cols * rows;
    let (shown, rest) = if group.entries.len() > cap {
        let rest: u32 = group.entries[cap - 1..].iter().map(|e| e.count).sum();
        (cap - 1, Some(rest))
    } else {
        (group.entries.len(), None)
    };
    let cell_h = d.well.1 + bar_gap + bar_h;
    let place = |i: usize| {
        let (r, col) = (i / cols, i % cols);
        (
            plate.x + pad + col as f32 * (d.well.0 + gap),
            plate.y + half + row + r as f32 * (cell_h + gap),
        )
    };
    let small = px(d, s.small_px);
    for (i, e) in group.entries.iter().take(shown).enumerate() {
        let (x, y) = place(i);
        let well = Rect::new(x, y, d.well.0, d.well.1);
        picture(ui, well, e.kind, &e.name, d);
        let count = format!("{}x", e.count);
        let (w, th) = ui.measure_px(&count, small);
        let tp = px(d, s.text_pad_px);
        let chip = Rect::new(
            x + d.well.0 - w - 2.0 * tp,
            y + d.well.1 - th - tp,
            w + 2.0 * tp,
            th + tp,
        );
        ui.fill(chip, c(s.chip));
        ui.text_px_at(chip.x + tp, chip.y + tp * 0.5, &count, small, body);
        let at = Rect::new(x, y + d.well.1 + bar_gap, d.well.0, bar_h);
        bar(ui, at, selection_panel::permille(e.hp, e.max_hp), d);
    }
    if let Some(rest) = rest {
        let (x, y) = place(shown);
        let rect = Rect::new(x, y, d.well.0, d.well.1 + bar_gap + bar_h);
        ui.fill(rect, c(s.back));
        let text = format!("+{rest}");
        let size = px(d, s.name_px);
        let (w, th) = ui.measure_px(&text, size);
        ui.text_px_at(
            x + (rect.w - w) * 0.5,
            (rect.y + (rect.h - th) * 0.5).round(),
            &text,
            size,
            body,
        );
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bar's colour by the thresholds of the shipped file; the number beside the bar says the same
    /// in words, so the colour is not the only sign.
    #[test]
    fn the_health_bar_is_green_amber_or_red_by_the_shipped_thresholds() {
        let look = ProductionLook::embedded();
        let (good, mid, low) = (
            (126, 190, 110, 255),
            (214, 184, 96, 255),
            (200, 84, 70, 255),
        );
        for (permille, want) in [
            (1000, good),
            (600, good),
            (599, mid),
            (250, mid),
            (249, low),
            (1, low),
            (0, low),
        ] {
            assert_eq!(health_colour(&look, permille), want, "{permille}");
        }
    }
}
