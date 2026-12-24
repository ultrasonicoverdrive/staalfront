//! Production in the sandbox (WP6.5): the progress bar under a factory that builds, the queue
//! readout of the selected factory and the rally flag. Presentation only: the queues, the progress
//! and the rally points are the simulation's ([`SimSnapshot::factories`]); nothing here decides
//! anything. The finished game's sidebar is WP11.1.
//!
//! The bar lies where the construction bar lies (under the front edge of the footprint) and is
//! drawn in the waiting colour while the factory waits for money or for a free spot. The readout
//! is a panel of lines on the left edge: the factory, its queue (the front item with its
//! progress) and the rally cell. Every number is `assets/config/production_look.ron`
//! ([`sf_data::production_look`]).

use sf_data::production_look::ProductionLook;
use sf_math::render_bridge::METRES_PER_CELL;
use sf_render::glam::Vec3;
use sf_render::pick::project_px;
use sf_sim::{BuildingFunction, EntityId, FactoryStatus, FactoryView, Kind};
use sf_ui::{Color, Face, Layer, Rect, Ui};

use crate::construction_view::{bar_rects, front_edge};
use crate::placement_view::GhostFrame;
use crate::selection::Selection;
use crate::selection_panel::Queue;
use crate::sim_snapshot::SimSnapshot;

/// The shipped look, read once.
pub fn shipped_look() -> &'static ProductionLook {
    static LOOK: std::sync::OnceLock<ProductionLook> = std::sync::OnceLock::new();
    LOOK.get_or_init(ProductionLook::embedded)
}

fn color(c: (u8, u8, u8, u8)) -> Color {
    Color(c.0, c.1, c.2, c.3)
}

/// The selected own factory (the lowest id if several are selected) and its function; `None`
/// when no factory is selected.
pub fn selected_factory(
    snap: &SimSnapshot,
    selection: &Selection,
) -> Option<(EntityId, BuildingFunction)> {
    selection.ids().iter().find_map(|&id| {
        let kind = snap.get(id)?.kind;
        Some((id, snap.menu().factory_function(kind)?))
    })
}

/// Whether the bar of the factory is drawn in the waiting colour: it is not gaining progress.
pub fn bar_waits(status: FactoryStatus) -> bool {
    !matches!(status, FactoryStatus::Building)
}

/// Draws the bar of every factory that has something in its queue that takes time, on `layer`.
/// `height(x, z)` is the terrain height in metres. Returns the number of bars drawn.
pub fn draw_bars(
    layer: &mut Layer<'_>,
    frame: &GhostFrame,
    height: &dyn Fn(f32, f32) -> f32,
    snap: &SimSnapshot,
    look: &ProductionLook,
) -> usize {
    let mut drawn = 0;
    for (id, view) in snap.factories() {
        if view.queue.is_empty() || view.front_ticks == 0 {
            continue;
        }
        let Some((left, right)) = front_edge(frame, height, snap, *id) else {
            continue;
        };
        let Some(rects) = bar_rects(left, right, view.front_permille, &look.bar, frame.ui_scale)
        else {
            continue;
        };
        let b = look.bar.back;
        layer.fill_quad(rects.back, Color(b.0, b.1, b.2, b.3));
        if let Some(fill) = rects.fill {
            let c = if bar_waits(view.status) {
                look.waiting
            } else {
                look.bar.fill
            };
            layer.fill_quad(fill, color(c));
        }
        drawn += 1;
    }
    drawn
}

/// The corners of a quad on the screen, clockwise from top left.
pub type Quad = [(f32, f32); 4];

/// The corners of the pole and of the flag of a rally flag standing at screen position `foot`
/// (the middle of the cell), as quads (clockwise from top left).
pub fn flag_quads(
    foot: [f32; 2],
    look: &sf_data::production_look::RallyLook,
    ui_scale: f32,
) -> (Quad, Quad) {
    let (pw, ph) = (
        f32::from(look.pole_width_px) * ui_scale,
        f32::from(look.pole_height_px) * ui_scale,
    );
    let (fw, fh) = (
        f32::from(look.flag_width_px) * ui_scale,
        f32::from(look.flag_height_px) * ui_scale,
    );
    let (x0, y0, y1) = (foot[0] - pw * 0.5, foot[1] - ph, foot[1]);
    let pole = [(x0, y0), (x0 + pw, y0), (x0 + pw, y1), (x0, y1)];
    // The flag hangs from the top of the pole, to the right.
    let fx = x0 + pw;
    let flag = [(fx, y0), (fx + fw, y0), (fx + fw, y0 + fh), (fx, y0 + fh)];
    (pole, flag)
}

/// Draws the rally flag of every factory that has a rally point; the ones of the `selected`
/// factories in their own colour. A flag of the local player's own factory is always drawn
/// ([`SimSnapshot::seen`] is true for the player's own objects, fog or not). Returns the number of
/// flags drawn.
pub fn draw_rally_flags(
    layer: &mut Layer<'_>,
    frame: &GhostFrame,
    height: &dyn Fn(f32, f32) -> f32,
    snap: &SimSnapshot,
    selected: &[EntityId],
    look: &ProductionLook,
) -> usize {
    let mut drawn = 0;
    for (id, view) in snap.factories() {
        let Some(cell) = view.rally else { continue };
        // The rally flag of a factory the local player does not see would give it away (WP8.3).
        if !snap.seen(*id) {
            continue;
        }
        let x = (cell.x as f32 + 0.5) * METRES_PER_CELL;
        let z = (cell.y as f32 + 0.5) * METRES_PER_CELL;
        let Some((foot, _)) = project_px(
            &frame.view_proj,
            Vec3::new(x, height(x, z), z),
            frame.viewport,
        ) else {
            continue;
        };
        let (pole, flag) = flag_quads(foot, &look.rally, frame.ui_scale);
        layer.fill_quad(pole, color(look.rally.pole));
        let c = if selected.contains(id) {
            look.rally.flag_selected
        } else {
            look.rally.flag
        };
        layer.fill_quad(flag, color(c));
        drawn += 1;
    }
    drawn
}

/// The two ends of the rally line of the factory `id` on the screen: from the middle of its exit
/// cell to the foot of its flag. `None` when the factory has no rally point, is not seen, has no exit
/// side, or either end is off the screen.
pub fn rally_line_ends(
    frame: &GhostFrame,
    height: &dyn Fn(f32, f32) -> f32,
    snap: &SimSnapshot,
    id: EntityId,
) -> Option<([f32; 2], [f32; 2])> {
    let cell = snap.factory_of(id)?.rally?;
    if !snap.seen(id) {
        return None;
    }
    let (ex, ey) = crate::rally::exit_cell_centre(snap, id)?;
    let at = |cx: f32, cy: f32| {
        let (x, z) = (cx * METRES_PER_CELL, cy * METRES_PER_CELL);
        project_px(
            &frame.view_proj,
            Vec3::new(x, height(x, z), z),
            frame.viewport,
        )
        .map(|(p, _)| p)
    };
    Some((at(ex, ey)?, at(cell.x as f32 + 0.5, cell.y as f32 + 0.5)?))
}

/// Draws the rally line (the colour and width of `production_look.ron`, `rally.line`) of each of the
/// `selected` factories that has a rally point: **only the selected ones**, so the map is not
/// crossed by a line per factory. Returns the number of lines drawn.
pub fn draw_rally_lines(
    layer: &mut Layer<'_>,
    frame: &GhostFrame,
    height: &dyn Fn(f32, f32) -> f32,
    snap: &SimSnapshot,
    selected: &[EntityId],
    look: &ProductionLook,
) -> usize {
    let width = f32::from(look.rally.line_width_px) * frame.ui_scale;
    let mut drawn = 0;
    for &id in selected {
        let Some((from, to)) = rally_line_ends(frame, height, snap, id) else {
            continue;
        };
        layer.line(
            (from[0], from[1]),
            (to[0], to[1]),
            width,
            color(look.rally.line),
        );
        drawn += 1;
    }
    drawn
}

/// How one line of the readout is coloured.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Accent,
    Warn,
}

/// Which part of the readout a line belongs to: lines of one part may share a row, and the parts give
/// way in a fixed order when the slot is full ([`rows`]).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// The factory and what it is doing.
    Status,
    /// The queue, the front item first.
    Queue,
    /// The rally cell and the unit on offer.
    Foot,
}

/// One line of the readout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub part: Part,
    pub text: String,
    /// The line without its details, for a full slot.
    pub brief: Option<String>,
    pub tone: Tone,
    /// How many queue items it stands for.
    pub items: usize,
}

impl Line {
    pub fn new(part: Part, text: impl Into<String>, tone: Tone) -> Line {
        Line {
            part,
            text: text.into(),
            brief: None,
            tone,
            items: 1,
        }
    }

    fn or_brief(mut self, brief: String) -> Line {
        self.brief = Some(brief);
        self
    }
}

/// The shipped words for what a factory is doing (`hud.ron`, `words.factory`).
fn factory_words() -> &'static sf_data::hud_look::FactoryWords {
    &crate::hud_layout::shipped_look().words.factory
}

/// The words for what a factory is doing; `name` turns a kind into its name.
pub fn status_words(status: FactoryStatus, name: &dyn Fn(Kind) -> String) -> String {
    let w = factory_words();
    match status {
        FactoryStatus::Idle => w.idle.clone(),
        FactoryStatus::Building => w.building.clone(),
        FactoryStatus::WaitingForMoney => w.waiting_credits.clone(),
        FactoryStatus::WaitingForExit => w.waiting_exit.clone(),
        FactoryStatus::MissingPrerequisite(k) => w.needs.replace("{name}", &name(k)),
        FactoryStatus::Stopped => w.stopped.clone(),
        FactoryStatus::NotStanding => w.not_standing.clone(),
    }
}

/// What a factory is doing in few words, the reason first: "waiting: credits". For a full slot, where
/// the long form ("waiting for credits") would be cut off at its end.
pub fn status_short(status: FactoryStatus, name: &dyn Fn(Kind) -> String) -> String {
    let w = factory_words();
    match status {
        FactoryStatus::WaitingForMoney => w.waiting_credits_short.clone(),
        FactoryStatus::WaitingForExit => w.waiting_exit_short.clone(),
        FactoryStatus::MissingPrerequisite(k) => w.needs_short.replace("{name}", &name(k)),
        FactoryStatus::Idle
        | FactoryStatus::Building
        | FactoryStatus::Stopped
        | FactoryStatus::NotStanding => status_words(status, name),
    }
}

/// The tone of the status line of a factory with `view`.
pub fn status_tone(view: &FactoryView) -> Tone {
    if bar_waits(view.status) && !view.queue.is_empty() {
        Tone::Warn
    } else {
        Tone::Plain
    }
}

/// The lines of the readout for the factory `title` with `view`: [`factory_lines`] of its queue
/// ([`crate::selection_panel::queue_of`]).
pub fn panel_lines(
    title: &str,
    view: Option<&FactoryView>,
    next: Option<(&str, u32, u32)>,
    name: &dyn Fn(Kind) -> String,
) -> Vec<Line> {
    let queue = view.map_or_else(Queue::idle, |v| crate::selection_panel::queue_of(v, name));
    factory_lines(title, None, &queue, next)
}

/// The lines of the readout for the factory `title`: its status and the `state` it is in as a structure
/// (being repaired, low power); the queue (the front item with its progress and the credits paid, then
/// the others, equal ones in a row as one line, "2-4. 3x rifleman"); the rally point; and last the unit
/// the queue key would add (`next`, with its price and build ticks, said in seconds). The words are the
/// ones the panel already has: they are made once per frame.
pub fn factory_lines(
    title: &str,
    state: Option<&str>,
    queue: &Queue,
    next: Option<(&str, u32, u32)>,
) -> Vec<Line> {
    let status = &queue.status;
    // Short, the reason stays and the name gives way: "waiting: credits - vehicle fac...".
    let brief = format!(
        "{} - {title}",
        status.brief.as_ref().unwrap_or(&status.text)
    );
    let text = format!("{title}: {}", status.text);
    let mut lines = vec![Line::new(Part::Status, text, status.tone).or_brief(brief)];
    lines.extend(state.map(|s| Line::new(Part::Status, s, Tone::Plain)));
    let mut n = 0;
    while let Some(item) = queue.tiles.get(n) {
        let label = &item.name;
        if let Some(permille) = item.permille {
            // In short the progress comes first, so a long name never pushes it off the row.
            let percent = permille / 10;
            let brief = format!("{}. {percent}% {label}", n + 1);
            let paid = queue.front_paid;
            let text = format!("{}. {label}  {percent}%  ({paid} credits paid)", n + 1);
            lines.push(Line::new(Part::Queue, text, Tone::Accent).or_brief(brief));
            n += 1;
            continue;
        }
        let equal = queue.tiles[n..]
            .iter()
            .take_while(|t| t.kind == item.kind)
            .count();
        let text = match equal {
            1 => format!("{}. {label}", n + 1),
            _ => format!("{}-{}. {equal}x {label}", n + 1, n + equal),
        };
        let mut line = Line::new(Part::Queue, text, Tone::Plain);
        line.items = equal;
        lines.push(line);
        n += equal;
    }
    // A cell number says nothing to a player; the flag on the map shows where. No rally point, no line.
    if queue.rally {
        let set = factory_words().rally_set.as_str();
        lines.push(Line::new(Part::Foot, set, Tone::Plain));
    }
    if let Some((label, cost, ticks)) = next {
        let seconds = (ticks + sf_math::TICKS_PER_SECOND / 2) / sf_math::TICKS_PER_SECOND;
        // In short the price stays: it is what the player decides on.
        let brief = format!("next: {label} ({cost})");
        let text = format!("next: {label} ({cost} credits, {seconds} s)");
        lines.push(Line::new(Part::Foot, text, Tone::Plain).or_brief(brief));
    }
    lines
}

/// The ink of a line of `tone` on a plate of the HUD.
pub fn ink(tone: Tone) -> Color {
    let ink = &crate::hud_material::shipped().ink;
    match tone {
        Tone::Plain => ink.bone,
        Tone::Accent => ink.gold,
        Tone::Warn => ink.rust,
    }
}

/// The face of the selection readout and the panel: the condensed display face, as the deck's names and
/// prices (the 12 px floor of the UI stays).
pub const FACE: Face = Face::Display;

/// `text` with its first letter in capitals: how a player reads a name or a state.
pub fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// `text` as the heading of a plate: in capitals.
pub fn heading(text: &str) -> String {
    text.to_uppercase()
}

fn measure(ui: &Ui, text: &str, px: f32) -> (f32, f32) {
    ui.measure_face(FACE, text, px, 0.0)
}

fn shorten(ui: &Ui, text: &str, px: f32, room: f32) -> String {
    ui.shorten_in(FACE, text, px, room)
}

/// `text` on one line of `room` pixels, or on two broken at a space when it is wider (the second cut
/// short with "..." when it is still too wide).
fn wrapped(ui: &Ui, text: &str, px: f32, room: f32) -> Vec<String> {
    let fits = |t: &str| measure(ui, t, px).0 <= room;
    if !fits(text) {
        let cut = text
            .char_indices()
            .filter(|&(i, c)| c == ' ' && !text[..i].trim().is_empty())
            .map(|(i, _)| i)
            .take_while(|&i| fits(text[..i].trim_end()))
            .last();
        if let Some(i) = cut {
            let tail = shorten(ui, text[i..].trim_start(), px, room);
            return vec![text[..i].trim_end().to_owned(), tail];
        }
    }
    vec![shorten(ui, text, px, room)]
}

/// One row of the readout: the texts that stand beside each other.
pub type Row = Vec<(String, Tone)>;

/// The readout as it fits its plate ([`rows`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Readout {
    pub rows: Vec<Row>,
    /// How many things (queue items, lines) are not on a row but counted by a "+N more"; 0 when the
    /// whole readout stands.
    pub left_out: usize,
    /// How many of the steps of [`rows`] had to give way; 0 when every detail stands.
    pub given_up: usize,
}

/// One text of a row while the readout is being fitted.
struct Piece {
    text: String,
    tone: Tone,
    /// How many things it stands for.
    items: usize,
    /// It only counts what is left out ("+3 more").
    counts: bool,
}

impl Piece {
    fn new(text: String, tone: Tone, items: usize) -> Piece {
        Piece {
            text,
            tone,
            items,
            counts: false,
        }
    }

    /// "+N more" for `left` things that have no row.
    fn more(left: usize) -> Piece {
        Piece {
            counts: true,
            ..Piece::new(format!("+{left} more"), Tone::Plain, left)
        }
    }
}

/// How much of the readout is given up to make it fit.
#[derive(Copy, Clone)]
struct Fit {
    /// The queue lines, the foot lines and the status are in their short form, on one row each.
    brief: [bool; 3],
    /// How many queue lines are shown.
    queue: usize,
}

/// The rows of the readout in a plate `width` pixels wide (the selection slot, WP11.17i): the
/// optional `header`, then the lines. Lines of one part stand beside each other while they fit; a line
/// too wide for the plate goes on in a second row. When that makes more rows than `max_height` holds,
/// this gives way, in this order, until it fits: the details of the queue (the credits paid), the
/// details of the foot (price and time), the last queue lines, for which "+N more" stands, and the
/// second row of the status. What still does not fit is counted in the last row, so nothing goes
/// without a word ([`Readout::left_out`] is that count). `scale` is the HUD's scale.
pub fn rows(
    ui: &Ui,
    header: Option<&str>,
    lines: &[Line],
    look: &ProductionLook,
    (width, max_height): (f32, f32),
    scale: f32,
) -> Readout {
    let p = &look.panel;
    let px = f32::from(p.text_px) * scale;
    let gap = (f32::from(p.pad_px) * scale).round();
    let room = (width - 2.0 * gap).max(0.0);
    let queue = lines.iter().filter(|l| l.part == Part::Queue).count();
    let build = |fit: Fit| -> Vec<Vec<Piece>> {
        let mut rows: Vec<Vec<Piece>> = Vec::new();
        rows.extend(header.map(|h| {
            let text = shorten(ui, &sentence(h), px, room);
            vec![Piece::new(text, Tone::Plain, 1)]
        }));
        let [q, f, s] = fit.brief;
        for (part, brief) in [(Part::Status, s), (Part::Queue, q), (Part::Foot, f)] {
            let mut of: Vec<&Line> = lines.iter().filter(|l| l.part == part).collect();
            let mut more = None;
            if part == Part::Queue && fit.queue < of.len() {
                more = Some(Piece::more(of.drain(fit.queue..).map(|l| l.items).sum()));
            }
            // Each line as the pieces it takes: one, or two when it goes on in a second row.
            let pieces = of.into_iter().map(|line| {
                let texts = match brief {
                    true => vec![shorten(
                        ui,
                        &sentence(line.brief.as_ref().unwrap_or(&line.text)),
                        px,
                        room,
                    )],
                    false => wrapped(ui, &sentence(&line.text), px, room),
                };
                let piece = |t| Piece::new(t, line.tone, line.items);
                texts.into_iter().map(piece).collect::<Vec<_>>()
            });
            // The width taken in the last row, while another line may stand beside it.
            let mut taken: Option<f32> = None;
            for mut of_line in pieces.chain(more.map(|m| vec![m])) {
                let w = measure(ui, &of_line[0].text, px).0;
                match (taken, rows.last_mut()) {
                    (Some(x), Some(row)) if of_line.len() == 1 && x + gap + w <= room => {
                        row.append(&mut of_line);
                        taken = Some(x + gap + w);
                    }
                    _ => {
                        taken = (of_line.len() == 1).then_some(w);
                        rows.extend(of_line.into_iter().map(|p| vec![p]));
                    }
                }
            }
        }
        rows
    };
    let details = [[false; 3], [true, false, false], [true, true, false]];
    let steps = details
        .into_iter()
        .map(|brief| Fit { brief, queue })
        .chain((1..queue).rev().map(|queue| Fit {
            brief: [true, true, false],
            queue,
        }))
        .chain([Fit {
            brief: [true; 3],
            queue: queue.min(1),
        }]);
    let shown = |rows: Vec<Vec<Piece>>, given_up: usize| -> Readout {
        let counted = rows.iter().flatten().filter(|p| p.counts);
        let left_out = counted.map(|p| p.items).sum();
        let plain = |row: Vec<Piece>| row.into_iter().map(|p| (p.text, p.tone)).collect();
        Readout {
            rows: rows.into_iter().map(plain).collect(),
            left_out,
            given_up,
        }
    };
    let mut rows = Vec::new();
    let mut given_up = 0;
    for (step, fit) in steps.enumerate() {
        rows = build(fit);
        given_up = step;
        if rows_height(rows.len(), look, scale) <= max_height {
            return shown(rows, given_up);
        }
    }
    let fits = (1..rows.len())
        .rev()
        .find(|&n| rows_height(n, look, scale) <= max_height)
        .unwrap_or(0);
    let left = rows.drain(fits.saturating_sub(1)..).flatten();
    let left: usize = left.map(|p| p.items).sum();
    if fits > 0 {
        rows.push(vec![Piece::more(left)]);
    }
    shown(rows, given_up + 1)
}

/// The height of a plate for `n` rows: the rows and half the padding above and below them.
pub fn rows_height(n: usize, look: &ProductionLook, scale: f32) -> f32 {
    let half_pad = (f32::from(look.panel.pad_px) * scale * 0.5).round();
    n as f32 * (f32::from(look.panel.line_px) * scale).round() + 2.0 * half_pad
}

/// Draws `rows` inside `rect`, as many as fit. Returns how many it drew.
pub fn draw_rows(
    ui: &mut Ui,
    rows: &[Row],
    look: &ProductionLook,
    rect: Rect,
    scale: f32,
) -> usize {
    let p = &look.panel;
    let px = f32::from(p.text_px) * scale;
    let pad = (f32::from(p.pad_px) * scale).round();
    let row = (f32::from(p.line_px) * scale).round();
    let mut y = rect.y + (f32::from(p.pad_px) * scale * 0.5).round();
    let mut drawn = 0;
    for texts in rows {
        if y + row > rect.bottom() {
            break;
        }
        let mut x = rect.x + pad;
        for (text, tone) in texts {
            let (text_w, text_h) = measure(ui, text, px);
            let at = (x.round(), (y + (row - text_h) * 0.5).round());
            crate::hud_material::write(ui, at, text, px, ink(*tone));
            x += text_w + pad;
        }
        y += row;
        drawn += 1;
    }
    drawn
}

/// The unit a queue key would add: `menu[index % len]` of the units the factory builds for the
/// player's faction. `None` for an empty menu.
pub fn menu_pick(menu: &[Kind], index: usize) -> Option<Kind> {
    (!menu.is_empty()).then(|| menu[index % menu.len()])
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_sim::{Cell, QueueItem};

    fn name(k: Kind) -> String {
        format!("kind{}", k.0)
    }

    fn view(status: FactoryStatus) -> FactoryView {
        FactoryView {
            queue: vec![
                QueueItem {
                    kind: Kind(7),
                    free: false,
                },
                QueueItem {
                    kind: Kind(9),
                    free: false,
                },
            ],
            front_permille: 425,
            front_ticks: 80,
            status,
            rally: Some(Cell::new(31, 12)),
            repeat: false,
            front_paid: 85,
        }
    }

    #[test]
    fn the_readout_names_every_queue_item_and_the_front_progress() {
        let lines = panel_lines(
            "barracks",
            Some(&view(FactoryStatus::Building)),
            Some(("rifle", 100, 60)),
            &name,
        );
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "barracks: building",
                "1. kind7  42%  (85 credits paid)",
                "2. kind9",
                "rally point set",
                "next: rifle (100 credits, 3 s)"
            ]
        );
        assert_eq!(lines[1].tone, Tone::Accent);
        assert_eq!(lines[0].tone, Tone::Plain);
    }

    #[test]
    fn a_waiting_factory_is_in_the_warning_tone_and_says_why() {
        let l = panel_lines(
            "factory",
            Some(&view(FactoryStatus::WaitingForMoney)),
            None,
            &name,
        );
        assert_eq!(
            (l[0].text.as_str(), l[0].tone),
            ("factory: waiting for credits", Tone::Warn)
        );
        let l = panel_lines(
            "factory",
            Some(&view(FactoryStatus::WaitingForExit)),
            None,
            &name,
        );
        assert!(l[0].text.contains("exit blocked"));
        assert!(bar_waits(FactoryStatus::WaitingForExit));
        assert!(bar_waits(FactoryStatus::WaitingForMoney));
        assert!(!bar_waits(FactoryStatus::Building));
    }

    #[test]
    fn a_missing_prerequisite_is_named() {
        assert_eq!(
            status_words(FactoryStatus::MissingPrerequisite(Kind(4)), &name),
            "needs a kind4 first"
        );
    }

    #[test]
    fn a_factory_without_a_view_reads_idle() {
        let l = panel_lines("barracks", None, None, &name);
        assert_eq!(l[0].text, "barracks: idle");
    }

    /// A plate too low for the readout says how many things it leaves out, in the last row and as a number;
    /// one that holds all of it leaves nothing out.
    #[test]
    fn the_readout_counts_what_it_leaves_out() {
        let ui = Ui::new(sf_ui::UiConfig::default());
        let look = ProductionLook::embedded();
        let lines = ["one", "two", "three", "four"].map(|t| Line::new(Part::Queue, t, Tone::Plain));
        let fit = |rows: usize| {
            // A width for one of these on a row, not two.
            let max = rows_height(rows, &look, 1.0);
            super::rows(&ui, None, &lines, &look, (60.0, max), 1.0)
        };
        assert_eq!((fit(4).rows.len(), fit(4).left_out), (4, 0));
        for (n, left) in [(3, 2), (2, 3), (1, 4)] {
            let r = fit(n);
            assert_eq!((r.rows.len(), r.left_out), (n, left));
            assert_eq!(r.rows[n - 1][0].0, format!("+{left} more"));
        }
        assert!(fit(0).rows.is_empty());
    }

    /// Equal items in a row are one line; the front item, which has a progress, is always its own.
    #[test]
    fn equal_items_in_a_row_are_one_line() {
        let mut v = view(FactoryStatus::Building);
        let item = |k| QueueItem {
            kind: Kind(k),
            free: false,
        };
        v.queue = [7, 7, 7, 9, 7].map(item).to_vec();
        let lines = panel_lines("barracks", Some(&v), None, &name);
        let queue: Vec<(&str, usize)> = lines
            .iter()
            .filter(|l| l.part == Part::Queue)
            .map(|l| (l.text.as_str(), l.items))
            .collect();
        assert_eq!(
            queue,
            [
                ("1. kind7  42%  (85 credits paid)", 1),
                ("2-3. 2x kind7", 2),
                ("4. kind9", 1),
                ("5. kind7", 1)
            ]
        );
    }

    #[test]
    fn the_flag_hangs_from_the_top_of_the_pole_on_the_foot() {
        let look = ProductionLook::embedded().rally;
        let (pole, flag) = flag_quads([100.0, 200.0], &look, 1.0);
        assert_eq!(pole[2].1, 200.0);
        assert_eq!(pole[0].1, 200.0 - f32::from(look.pole_height_px));
        assert_eq!(flag[0].1, pole[0].1);
        assert_eq!(flag[0].0, pole[1].0);
        assert_eq!(flag[1].0 - flag[0].0, f32::from(look.flag_width_px));
        assert_eq!(flag[2].1 - flag[0].1, f32::from(look.flag_height_px));
        // The UI scale scales it.
        let (_, big) = flag_quads([100.0, 200.0], &look, 2.0);
        assert_eq!(big[1].0 - big[0].0, 2.0 * f32::from(look.flag_width_px));
    }

    #[test]
    fn the_menu_pick_wraps_and_an_empty_menu_picks_nothing() {
        let m = [Kind(3), Kind(5), Kind(8)];
        assert_eq!(menu_pick(&m, 0), Some(Kind(3)));
        assert_eq!(menu_pick(&m, 4), Some(Kind(5)));
        assert_eq!(menu_pick(&[], 2), None);
    }
}
