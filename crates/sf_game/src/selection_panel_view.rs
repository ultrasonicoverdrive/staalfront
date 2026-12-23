//! The selection slot's panel, drawn (WP11.17i part two): one picture, name, health bar and state; a
//! factory's queue as small tiles; a group as pictures with counts. The model is
//! [`crate::selection_panel`]; the numbers are `production_look.ron` (`selection`, `panel`) and the
//! picture and the tile are the build deck's (`hud.ron`). The small pictures are the deck's own atlas
//! blocks ([`crate::sidebar_pictures`]); the large one of a single thing has a room of its own, filled
//! only when the kind or the size changes ([`crate::sidebar_pictures::Portrait`]).
//!
//! [`draw`] makes the plate as high as its parts need, on the lower edge of the area it is given, or
//! returns `false` when the parts do not fit: the caller then draws the plain text readout
//! ([`crate::production_view::rows`]), which counts what it leaves out, so nothing goes without a word.
//! A picture gives way first (the text keeps the whole width, and a name is never cut beside a picture),
//! then the second row of a group.

use sf_data::production_look::ProductionLook;
use sf_sim::Kind;
use sf_ui::{Color, Rect, Ui};

use crate::production_view::{self, FACE, Line, Part, Tone, sentence};
use crate::selection_panel::{self, Group, Livery, One, Panel, Tile};
use crate::sidebar_pictures::{self, Pictures, Sprite};

/// Everything [`draw`] needs besides the model and the room.
pub struct Draw<'a> {
    pub look: &'a ProductionLook,
    /// The HUD's scale.
    pub scale: f32,
    /// The deck's picture well and tile at this scale (`DeckParts`), physical pixels.
    pub well: (f32, f32),
    pub tile: (f32, f32),
    /// The height of a progress bar of the deck.
    pub bar_h: f32,
    /// The dark plate of the deck's tiles and the strip under a picture (`sidebar.ron`).
    pub tile_back: Color,
    pub strip_back: Color,
    pub pictures: Option<Pictures<'a>>,
    /// The readout lines of the factory besides its status and queue: the rally and the next unit.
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

/// Gives the picture of a kind as a faction has it, for a size in pixels; `None` = there is none.
pub type LargePicture<'a> =
    &'a mut dyn FnMut(&mut Ui, (Livery, Kind), (u16, u16)) -> Option<Sprite>;

/// Draws `panel` on the lower edge of `area`; `false` when it does not fit (nothing is drawn then).
/// `large` is asked for the picture of a single thing, once, when it is drawn.
pub fn draw(ui: &mut Ui, panel: &Panel, area: Rect, d: &Draw, large: LargePicture) -> bool {
    match panel {
        Panel::One(one) => draw_one(ui, one, area, d, large),
        Panel::Group(group) => draw_group(ui, group, area, d),
    }
}

/// Text in the panel's face with its top left at `(x, y)`.
fn text(ui: &mut Ui, x: f32, y: f32, t: &str, size: f32, colour: Color) {
    ui.text_face_at(FACE, (x, y), t, size, colour, 0.0);
}

fn width(ui: &Ui, t: &str, size: f32) -> (f32, f32) {
    ui.measure_face(FACE, t, size, 0.0)
}

/// A picture of `kind` in `rect`: the deck's picture, or a well with the name when the role has none.
fn picture(ui: &mut Ui, rect: Rect, kind: Kind, name: &str, d: &Draw) {
    let sprite = d
        .pictures
        .and_then(|p| p.set.sprite(kind).map(|s| (s, p.tint)));
    match sprite {
        Some((sprite, tint)) => sidebar_pictures::draw(ui, rect, sprite, tint),
        None => {
            let size = px(d, d.look.selection.small_px);
            let room = rect.w - 2.0 * px(d, d.look.selection.text_pad_px);
            let label = ui.shorten_in(FACE, &sentence(name), size, room);
            let (w, h) = width(ui, &label, size);
            let body = ui.theme().text.body;
            text(
                ui,
                rect.x + (rect.w - w) * 0.5,
                rect.y + (rect.h - h) * 0.5,
                &label,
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
    if let Some(other) = &one.other {
        let tone = if other.hostile {
            Tone::Warn
        } else {
            Tone::Plain
        };
        lines.push(Line::new(Part::Status, other.word.clone(), tone));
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

/// The height of a queue tile: the picture and the strip under it.
fn tile_h(d: &Draw) -> f32 {
    d.well.1 + px(d, d.look.selection.strip_px)
}

/// How a single thing's plate is laid out.
struct OnePlan {
    /// The picture's size, on its plate left of the text; `None` = no picture.
    picture: Option<(f32, f32)>,
    rows: Vec<production_view::Row>,
    /// What the rows had to give up ([`production_view::Readout::given_up`]).
    given_up: usize,
    /// Where the readout rows begin, from the plate's top.
    rows_at: f32,
    total: f32,
}

/// The width the parts beside a picture `picture` get in a plate `plate_w` wide: where they begin from the
/// plate's inside, and how wide they are. The fitting and the drawing both ask it.
fn beside(plate_w: f32, picture: Option<(f32, f32)>, d: &Draw) -> (f32, f32) {
    let (m, gap) = (
        px(d, d.look.selection.margin_px),
        px(d, d.look.selection.gap_px),
    );
    let left = picture.map_or(0.0, |(w, _)| w + gap);
    (left, plate_w - 2.0 * m - left)
}

/// The width of the health numbers and the space before them; 0 without any.
fn health_room(ui: &Ui, one: &One, d: &Draw) -> f32 {
    let s = &d.look.selection;
    health_text(one).map_or(0.0, |t| {
        width(ui, &t, px(d, s.small_px)).0 + px(d, s.gap_px)
    })
}

fn health_text(one: &One) -> Option<String> {
    one.health.map(|(hp, max)| format!("{hp} / {max}"))
}

/// The plate with the picture in the size `picture` (or without one); `None` when the parts do not fit
/// beside it, or the name or a row would have to be cut.
fn fit_one(
    ui: &Ui,
    one: &One,
    lines: &[Line],
    area: Rect,
    d: &Draw,
    picture: Option<(f32, f32)>,
) -> Option<OnePlan> {
    let (p, s) = (&d.look.panel, &d.look.selection);
    let (m, gap) = (px(d, s.margin_px), px(d, s.gap_px));
    let bar_gap = (gap * 0.5).round();
    let row = px(d, p.line_px);
    let half = (px(d, p.pad_px) * 0.5).round();
    let (_, tw) = beside(area.w, picture, d);
    if tw <= 0.0 {
        return None;
    }
    if picture.is_some() {
        let name = width(ui, &sentence(&one.name), px(d, s.name_px)).0;
        if name + health_room(ui, one, d) > tw {
            return None;
        }
    }
    let health = match one.health {
        Some(_) => bar_gap + px(d, s.bar_height_px).max(1.0),
        None => 0.0,
    };
    let head = m + row + health;
    let foot = match one.queue.as_ref().filter(|q| !q.tiles.is_empty()) {
        Some(_) => bar_gap + tile_h(d) + m,
        None => m,
    };
    let room = area.h - head - foot;
    let (mut rows, mut given_up) = (Vec::new(), 0);
    if !lines.is_empty() {
        // The readout's rows carry their own half padding in `rows`; this plate has its margins.
        let pad = px(d, p.pad_px);
        let size = (tw + 2.0 * pad, room + 2.0 * half);
        let readout = production_view::rows(ui, None, lines, d.look, size, d.scale);
        // A readout that leaves something out is none: the plain text readout, which has the whole
        // slot, is better then.
        if readout.rows.is_empty() || readout.left_out > 0 {
            return None;
        }
        let cut = |(t, _): &(String, Tone)| t.ends_with("...");
        if picture.is_some() && readout.rows.iter().flatten().any(cut) {
            return None;
        }
        (rows, given_up) = (readout.rows, readout.given_up);
    }
    let rows_h = rows.len() as f32 * row;
    let total = (head + rows_h + foot).max(picture.map_or(0.0, |(_, h)| 2.0 * m + h));
    (rows_h <= room && total <= area.h).then_some(OnePlan {
        picture,
        rows,
        given_up,
        rows_at: head,
        total,
    })
}

/// How a single thing's plate is laid out: with a picture as high as the plate's inside, between
/// `portrait_min_px` and `portrait_max_px`, while everything fits beside it; else (`with_picture` is
/// false, or it does not) without one. A larger picture leaves the text less width, which can make more
/// rows and a higher plate, so the size is grown until both agree; the last size that fits stands. It does not
/// grow at the cost of a detail (the price of the next unit).
fn plan_one(ui: &Ui, one: &One, area: Rect, d: &Draw, with_picture: bool) -> Option<OnePlan> {
    let s = &d.look.selection;
    let lines = one_lines(one, d);
    let mut best: Option<OnePlan> = None;
    if with_picture {
        let most = px(d, s.portrait_max_px).max(1.0);
        let mut h = px(d, s.portrait_min_px).clamp(1.0, most);
        loop {
            let size = ((h * d.well.0 / d.well.1).round(), h);
            let Some(plan) = fit_one(ui, one, &lines, area, d, Some(size)) else {
                break;
            };
            if best.as_ref().is_some_and(|b| plan.given_up > b.given_up) {
                break;
            }
            let inside = (plan.total - 2.0 * px(d, s.margin_px)).min(most).round();
            best = Some(plan);
            if inside <= h {
                break;
            }
            h = inside;
        }
    }
    best.or_else(|| fit_one(ui, one, &lines, area, d, None))
}

fn draw_one(ui: &mut Ui, one: &One, area: Rect, d: &Draw, large: LargePicture) -> bool {
    let Some(mut plan) = plan_one(ui, one, area, d, one.livery.is_some()) else {
        return false;
    };
    let mut sprite = None;
    if let (Some((w, h)), Some(livery)) = (plan.picture, one.livery) {
        sprite = large(ui, (livery, one.kind), (w as u16, h as u16)).map(|s| (s, livery.tint));
        if sprite.is_none() {
            // Nothing to show: a plate without a hole where the picture would be.
            let Some(bare) = plan_one(ui, one, area, d, false) else {
                return false;
            };
            plan = bare;
        }
    }
    let (p, s) = (&d.look.panel, &d.look.selection);
    let (m, gap) = (px(d, s.margin_px), px(d, s.gap_px));
    let bar_gap = (gap * 0.5).round();
    let row = px(d, p.line_px);
    let pad = px(d, p.pad_px);
    let half = (pad * 0.5).round();
    let bar_h = px(d, s.bar_height_px).max(1.0);
    let plate = Rect::new(area.x, area.bottom() - plan.total, area.w, plan.total);
    ui.panel_rect(plate);
    if let (Some((w, h)), Some((sprite, tint))) = (plan.picture, sprite) {
        // The picture on the dark plate of the deck's tiles, which is as high as the panel's inside.
        let inside = plan.total - 2.0 * m;
        let back = Rect::new(plate.x + m, plate.y + m, w, inside);
        ui.fill(back, d.tile_back);
        let rect = Rect::new(back.x, back.y + ((inside - h) * 0.5).round(), w, h);
        sidebar_pictures::draw(ui, rect, sprite, tint);
    }
    let (left, tw) = beside(plate.w, plan.picture, d);
    let tx = plate.x + m + left;
    // The name left, the health numbers right.
    let small = px(d, s.small_px);
    let hp_text = health_text(one);
    let hp_w = hp_text.as_ref().map_or(0.0, |t| width(ui, t, small).0);
    let name_px = px(d, s.name_px);
    let room = tw - health_room(ui, one, d);
    let name = ui.shorten_in(FACE, &sentence(&one.name), name_px, room.max(0.0));
    let (_, name_h) = width(ui, &name, name_px);
    let colour = match &one.other {
        Some(other) if other.hostile => c(s.enemy),
        _ => ui.theme().text.heading,
    };
    text(
        ui,
        tx,
        (plate.y + m + (row - name_h) * 0.5).round(),
        &name,
        name_px,
        colour,
    );
    if let (Some(t), Some((hp, max))) = (&hp_text, one.health) {
        let (_, h) = width(ui, t, small);
        let body = ui.theme().text.body;
        text(
            ui,
            tx + tw - hp_w,
            (plate.y + m + (row - h) * 0.5).round(),
            t,
            small,
            body,
        );
        let at = Rect::new(tx, plate.y + m + row + bar_gap, tw, bar_h);
        bar(
            ui,
            at,
            selection_panel::permille(u64::from(hp), u64::from(max)),
            d,
        );
    }
    if !plan.rows.is_empty() {
        let rect = Rect::new(
            tx - pad,
            plate.y + plan.rows_at - half,
            tw + 2.0 * pad,
            plan.rows.len() as f32 * row + 2.0 * half,
        );
        production_view::draw_rows(ui, &plan.rows, d.look, rect, d.scale);
    }
    if let Some(q) = one.queue.as_ref().filter(|q| !q.tiles.is_empty()) {
        let y = plate.bottom() - m - tile_h(d);
        draw_tiles(ui, &q.tiles, Rect::new(tx, y, tw, tile_h(d)), gap, d);
    }
    true
}

/// A small text on a chip in the lower right corner of `well`.
fn chip(ui: &mut Ui, well: Rect, t: &str, d: &Draw) {
    let s = &d.look.selection;
    let small = px(d, s.small_px);
    let tp = px(d, s.text_pad_px);
    let (w, h) = width(ui, t, small);
    let (cw, ch) = (w + 2.0 * tp, h + tp);
    let at = Rect::new(well.right() - cw, well.bottom() - ch, cw, ch);
    ui.fill(at, c(s.chip));
    let body = ui.theme().text.body;
    text(ui, at.x + tp, at.y + tp * 0.5, t, small, body);
}

/// The queue as small tiles from `at.x`, as many as `at.w` holds, each on the deck's dark plate: the
/// picture, and in the strip under it the item's number left and, for the front one, its percent right
/// with the progress bar in the strip's lowest rows (the waiting colour while the factory waits). The
/// last place says how many items are left.
fn draw_tiles(ui: &mut Ui, tiles: &[Tile], at: Rect, gap: f32, d: &Draw) {
    let fit = (((at.w + gap) / (d.tile.0 + gap)).floor() as usize).max(1);
    let (shown, left) = if tiles.len() > fit {
        (fit - 1, tiles.len() - (fit - 1))
    } else {
        (tiles.len(), 0)
    };
    let s = &d.look.selection;
    let small = px(d, s.small_px);
    let tp = px(d, s.text_pad_px);
    let body = ui.theme().text.body;
    let strip_h = px(d, s.strip_px);
    for (i, tile) in tiles.iter().take(shown).enumerate() {
        let x = at.x + i as f32 * (d.tile.0 + gap);
        ui.fill(Rect::new(x, at.y, d.tile.0, at.h), d.tile_back);
        let well = Rect::new(x, at.y, d.tile.0, d.well.1);
        picture(ui, well, tile.kind, &tile.name, d);
        let strip = Rect::new(x, well.bottom(), d.tile.0, strip_h);
        ui.fill(strip, d.strip_back);
        let (_, h) = width(ui, "0", small);
        let ty = (strip.y + (strip_h - d.bar_h - h) * 0.5).round();
        text(ui, x + tp, ty, &(i + 1).to_string(), small, body);
        if let Some(permille) = tile.permille {
            let t = format!("{}%", permille / 10);
            let (w, _) = width(ui, &t, small);
            text(ui, x + d.tile.0 - w - tp, ty, &t, small, body);
            let fill = if tile.waits {
                d.look.waiting
            } else {
                d.look.bar.fill
            };
            let b = Rect::new(x, strip.bottom() - d.bar_h, d.tile.0, d.bar_h);
            ui.fill(b, c(d.look.bar.back));
            let w = (b.w * f32::from(permille) / 1000.0).round();
            ui.fill(Rect::new(b.x, b.y, w, b.h), c(fill));
        }
    }
    if left > 0 {
        let x = at.x + shown as f32 * (d.tile.0 + gap);
        let rect = Rect::new(x, at.y, d.tile.0, at.h);
        ui.fill(rect, d.tile_back);
        let t = format!("+{left}");
        let size = px(d, s.name_px);
        let (w, h) = width(ui, &t, size);
        text(
            ui,
            x + (rect.w - w) * 0.5,
            (rect.y + (rect.h - h) * 0.5).round(),
            &t,
            size,
            body,
        );
    }
}

fn plan_group(group: &Group, area: Rect, d: &Draw) -> Option<(usize, usize, f32)> {
    let (p, s) = (&d.look.panel, &d.look.selection);
    let (m, gap) = (px(d, s.margin_px), px(d, s.gap_px));
    let bar_gap = (gap * 0.5).round();
    let row = px(d, p.line_px);
    let cell_h = d.well.1 + bar_gap + px(d, s.bar_height_px).max(1.0);
    let cols = ((area.w - 2.0 * m + gap) / (d.well.0 + gap)).floor() as usize;
    if cols < 2 {
        return None;
    }
    for rows in [2usize, 1] {
        let total = 2.0 * m + row + rows as f32 * cell_h + (rows - 1) as f32 * gap;
        if total > area.h {
            continue;
        }
        // One row is enough while every kind has its place.
        let rows = if group.entries.len() <= cols { 1 } else { rows };
        let total = 2.0 * m + row + rows as f32 * cell_h + (rows - 1) as f32 * gap;
        return Some((cols, rows, total));
    }
    None
}

fn draw_group(ui: &mut Ui, group: &Group, area: Rect, d: &Draw) -> bool {
    let Some((cols, rows, total)) = plan_group(group, area, d) else {
        return false;
    };
    let (p, s) = (&d.look.panel, &d.look.selection);
    let (m, gap) = (px(d, s.margin_px), px(d, s.gap_px));
    let bar_gap = (gap * 0.5).round();
    let row = px(d, p.line_px);
    let bar_h = px(d, s.bar_height_px).max(1.0);
    let plate = Rect::new(area.x, area.bottom() - total, area.w, total);
    ui.panel_rect(plate);
    // The header: "5 selected".
    let header = format!("{} {}", group.total, d.selected_word);
    let size = px(d, p.text_px);
    let header = ui.shorten_in(FACE, &sentence(&header), size, plate.w - 2.0 * m);
    let (_, h) = width(ui, &header, size);
    let body = ui.theme().text.body;
    text(
        ui,
        plate.x + m,
        (plate.y + m + (row - h) * 0.5).round(),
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
            plate.x + m + col as f32 * (d.well.0 + gap),
            plate.y + m + row + r as f32 * (cell_h + gap),
        )
    };
    for (i, e) in group.entries.iter().take(shown).enumerate() {
        let (x, y) = place(i);
        ui.fill(Rect::new(x, y, d.well.0, cell_h), d.tile_back);
        let well = Rect::new(x, y, d.well.0, d.well.1);
        picture(ui, well, e.kind, &e.name, d);
        let count = format!("{}x", e.count);
        chip(ui, well, &count, d);
        let at = Rect::new(x, y + d.well.1 + bar_gap, d.well.0, bar_h);
        bar(ui, at, selection_panel::permille(e.hp, e.max_hp), d);
    }
    if let Some(rest) = rest {
        let (x, y) = place(shown);
        let rect = Rect::new(x, y, d.well.0, cell_h);
        ui.fill(rect, d.tile_back);
        let t = format!("+{rest}");
        let size = px(d, s.name_px);
        let (w, th) = width(ui, &t, size);
        text(
            ui,
            x + (rect.w - w) * 0.5,
            (rect.y + (rect.h - th) * 0.5).round(),
            &t,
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
