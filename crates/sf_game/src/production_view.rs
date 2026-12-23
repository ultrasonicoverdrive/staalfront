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
use sf_ui::{Color, Layer, Rect, Ui};

use crate::construction_view::{bar_rects, front_edge};
use crate::placement_view::GhostFrame;
use crate::selection::Selection;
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

/// The words for what a factory is doing; `name` turns a kind into its name.
pub fn status_words(status: FactoryStatus, name: &dyn Fn(Kind) -> String) -> String {
    match status {
        FactoryStatus::Idle => "idle".to_owned(),
        FactoryStatus::Building => "building".to_owned(),
        FactoryStatus::WaitingForMoney => "waiting for credits".to_owned(),
        FactoryStatus::WaitingForExit => "exit blocked, holding the queue".to_owned(),
        FactoryStatus::MissingPrerequisite(k) => format!("needs a {} first", name(k)),
        FactoryStatus::Stopped => "stopped".to_owned(),
        FactoryStatus::NotStanding => "not standing".to_owned(),
    }
}

/// The lines of the readout for the factory `title` with `view`: the status, one line per queue
/// item (the front item with its progress and the credits paid) and the rally cell; and last the
/// unit the queue key would add (`next`, with its price and build ticks, said in seconds).
pub fn panel_lines(
    title: &str,
    view: Option<&FactoryView>,
    next: Option<(&str, u32, u32)>,
    name: &dyn Fn(Kind) -> String,
) -> Vec<(String, Tone)> {
    let mut lines = Vec::new();
    match view {
        None => lines.push((format!("{title}: idle, rally not set"), Tone::Plain)),
        Some(v) => {
            let tone = if bar_waits(v.status) && !v.queue.is_empty() {
                Tone::Warn
            } else {
                Tone::Plain
            };
            lines.push((format!("{title}: {}", status_words(v.status, name)), tone));
            for (n, item) in v.queue.iter().enumerate() {
                let label = name(item.kind);
                if n == 0 && v.front_ticks > 0 {
                    lines.push((
                        format!(
                            "1. {label}  {}%  ({} credits paid)",
                            v.front_permille / 10,
                            v.front_paid
                        ),
                        Tone::Accent,
                    ));
                } else {
                    lines.push((format!("{}. {label}", n + 1), Tone::Plain));
                }
            }
            lines.push((
                match v.rally {
                    Some(c) => format!("rally: {}", c),
                    None => "rally: not set".to_owned(),
                },
                Tone::Plain,
            ));
        }
    }
    if let Some((label, cost, ticks)) = next {
        lines.push((
            format!(
                "next: {label} ({cost} credits, {} s)",
                (ticks + sf_math::TICKS_PER_SECOND / 2) / sf_math::TICKS_PER_SECOND
            ),
            Tone::Plain,
        ));
    }
    lines
}

/// `text` on one line of `room` pixels, or on two broken at a space when it is wider (the second cut
/// short with "..." when it is still too wide).
fn wrapped(ui: &Ui, text: &str, px: f32, room: f32) -> Vec<String> {
    let fits = |t: &str| ui.measure_px(t, px).0 <= room;
    if !fits(text) {
        let cut = text
            .char_indices()
            .filter(|&(i, c)| c == ' ' && !text[..i].trim().is_empty())
            .map(|(i, _)| i)
            .take_while(|&i| fits(text[..i].trim_end()))
            .last();
        if let Some(i) = cut {
            let tail = ui.shorten(text[i..].trim_start(), px, room);
            return vec![text[..i].trim_end().to_owned(), tail];
        }
    }
    vec![ui.shorten(text, px, room)]
}

/// The rows of the readout in a plate `width` pixels wide (the selection slot, WP11.17i): the
/// optional `header`, then the lines, each on one row or, when it is too wide, on two. When that makes
/// more rows than fit in `max_height`, every line has one row, cut short with "...", so that no line
/// is lost to the second half of another. `scale` is the HUD's scale.
pub fn rows(
    ui: &Ui,
    header: Option<&str>,
    lines: &[(String, Tone)],
    look: &ProductionLook,
    (width, max_height): (f32, f32),
    scale: f32,
) -> Vec<(String, Tone)> {
    let p = &look.panel;
    let px = f32::from(p.text_px) * scale;
    let room = (width - 2.0 * (f32::from(p.pad_px) * scale).round()).max(0.0);
    let all = || {
        let header = header.map(|h| (h, Tone::Plain)).into_iter();
        header.chain(lines.iter().map(|(t, tone)| (t.as_str(), *tone)))
    };
    let rows: Vec<_> = all()
        .flat_map(|(text, tone)| {
            wrapped(ui, text, px, room)
                .into_iter()
                .map(move |t| (t, tone))
        })
        .collect();
    if rows_height(rows.len(), look, scale) <= max_height {
        return rows;
    }
    all()
        .map(|(text, tone)| (ui.shorten(text, px, room), tone))
        .collect()
}

/// The height of a plate for `n` rows: the rows and half the padding above and below them.
pub fn rows_height(n: usize, look: &ProductionLook, scale: f32) -> f32 {
    let half_pad = (f32::from(look.panel.pad_px) * scale * 0.5).round();
    n as f32 * (f32::from(look.panel.line_px) * scale).round() + 2.0 * half_pad
}

/// Draws `rows` inside `rect`, as many as fit. Returns how many it drew.
pub fn draw_rows(
    ui: &mut Ui,
    rows: &[(String, Tone)],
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
    for (text, tone) in rows {
        if y + row > rect.bottom() {
            break;
        }
        let c = match tone {
            Tone::Plain => look.text,
            Tone::Accent => look.accent,
            Tone::Warn => look.warn,
        };
        let (_, text_h) = ui.measure_px(text, px);
        ui.text_px_at(rect.x + pad, y + (row - text_h) * 0.5, text, px, color(c));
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
        let texts: Vec<&str> = lines.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(
            texts,
            [
                "barracks: building",
                "1. kind7  42%  (85 credits paid)",
                "2. kind9",
                "rally: (31, 12)",
                "next: rifle (100 credits, 3 s)"
            ]
        );
        assert_eq!(lines[1].1, Tone::Accent);
        assert_eq!(lines[0].1, Tone::Plain);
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
            l[0],
            ("factory: waiting for credits".to_owned(), Tone::Warn)
        );
        let l = panel_lines(
            "factory",
            Some(&view(FactoryStatus::WaitingForExit)),
            None,
            &name,
        );
        assert!(l[0].0.contains("exit blocked"));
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
        assert_eq!(l[0].0, "barracks: idle, rally not set");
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
