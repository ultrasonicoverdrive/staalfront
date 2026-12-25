//! The objectives of a mission on the screen (WP12.8-8, `docs/rules/hud.md`, "Objectives"): a plate in the upper right
//! corner with a row per objective that is shown, a mark for its state, and a head that folds the list away.
//!
//! The state of an objective is a variable of the mission's triggers ([`sf_data::mission::Objective`]), read from the
//! snapshot every frame. Nothing is kept here but whether the list is folded: after a load or a jump in a replay the
//! rows are right by themselves. Presentation only; the sizes and times are `assets/config/mission_look.ron`.

use sf_data::mission::MissionDef;
use sf_data::mission_look::{ObjectiveSizes, ObjectivesLook};
use sf_engine::{Action, Bindings};
use sf_sim::{MatchResult, PlayerId};
use sf_ui::motion::Curve;
use sf_ui::{Color, Cut, Glide, Rect, Sign, Ui, UiInput};

use crate::hud_layout::HudLayout;
use crate::hud_material::{FACE, measure, middle, shipped as material, stamp, write, write_flat};
use crate::match_view::{Standing, standing_of};

/// No text of the panel is smaller than this, in pixels of the screen.
const LEAST_TEXT: f32 = 12.0;

/// How an objective stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Not on the panel.
    Hidden,
    Open,
    Done,
    Failed,
}

impl State {
    /// The state behind the value of a trigger variable. A value that is no state is hidden.
    pub const fn of(value: i32) -> State {
        match value {
            1 => State::Open,
            2 => State::Done,
            3 => State::Failed,
            _ => State::Hidden,
        }
    }

    /// Its mark: a shape of its own for each, so that the colour is not needed.
    pub const fn sign(self) -> Sign {
        match self {
            State::Hidden | State::Open => Sign::Open,
            State::Done => Sign::Done,
            State::Failed => Sign::Cancel,
        }
    }

    fn ink(self) -> Color {
        let ink = &material().ink;
        match self {
            State::Hidden | State::Open => ink.bone,
            State::Done => ink.power,
            State::Failed => ink.rust,
        }
    }
}

/// The objectives of a mission file: the text of each and the place of its variable.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObjectiveList(Vec<(String, usize)>);

impl ObjectiveList {
    /// The objectives of `def`, in file order.
    pub fn of(def: &MissionDef) -> ObjectiveList {
        let place = |name: &str| def.variables.iter().position(|v| v.name == name);
        ObjectiveList(
            def.objectives
                .iter()
                .filter_map(|o| Some((o.text.clone(), place(&o.variable)?)))
                .collect(),
        )
    }

    /// How they stand with these `variables` of the triggers. In a match that `local` has lost, what was open has
    /// failed, whichever way it was lost. `None` for a mission without objectives.
    pub fn now(
        &self,
        variables: &[i32],
        result: Option<MatchResult>,
        local: PlayerId,
    ) -> Option<Objectives> {
        let lost = result.is_some_and(|r| standing_of(r, local) == Standing::Defeat);
        let rows = self.0.iter().map(|(text, at)| {
            let state = State::of(variables.get(*at).copied().unwrap_or(0));
            let state = match state {
                State::Open if lost => State::Failed,
                s => s,
            };
            (text.clone(), state)
        });
        (!self.0.is_empty()).then(|| Objectives {
            rows: rows.collect(),
            key: None,
        })
    }
}

/// The objectives as they stand in a frame, the hidden ones among them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Objectives {
    pub rows: Vec<(String, State)>,
    /// The key that folds the list, as the head names it.
    pub key: Option<String>,
}

impl Objectives {
    /// With the key that `bindings` give the folding.
    pub fn with_key(mut self, bindings: &Bindings) -> Objectives {
        self.key = crate::settings::primary_key_name(bindings, Action::ToggleObjectives);
        self
    }

    /// Whether the panel is there: some objective is shown.
    pub fn shown(&self) -> bool {
        self.rows.iter().any(|(_, s)| *s != State::Hidden)
    }
}

fn look() -> &'static ObjectivesLook {
    &crate::mission_notes::shipped_look().objectives
}

/// The sizes of a frame in physical pixels.
struct Pen {
    s: ObjectiveSizes,
    scale: f32,
    text: f32,
    small: f32,
}

impl Pen {
    fn of(hud: &HudLayout) -> Pen {
        let s = if hud.compact {
            look().compact
        } else {
            look().full
        };
        let px = |v: u16| (f32::from(v) * hud.scale).max(LEAST_TEXT);
        Pen {
            s,
            scale: hud.scale,
            text: px(s.text_px),
            small: px(s.small_px),
        }
    }

    fn px(&self, v: u16) -> f32 {
        (f32::from(v) * self.scale).round()
    }

    /// From one line of an objective to the next.
    fn step(&self) -> f32 {
        (self.text * 1.25).round()
    }
}

/// The left and the right edge of the open panel: in the upper right corner of the frame, clear of the mission text
/// at the left. Known before anything is drawn, so that the notices can keep out of it.
pub fn columns(hud: &HudLayout) -> (f32, f32) {
    let pen = Pen::of(hud);
    let right = hud.frame.right() - pen.px(hud.metrics.margin_px);
    let room = right - hud.mission.right() - pen.px(pen.s.gap_px);
    let wide = pen.px(pen.s.width_px);
    let least = pen.px(pen.s.least_px).min(wide);
    ((right - wide.min(room.max(least))).round(), right)
}

/// A row of the panel: which objective, its lines, and its top and height from the foot of the head.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    index: usize,
    lines: Vec<String>,
    y: f32,
    h: f32,
}

/// The rows that fit in `room` pixels under the head. What is short of room is cut in this order: the done ones to one
/// line, all to one line, the done ones away (the oldest first), and then the others from the end.
fn fit(ui: &Ui, model: &Objectives, pen: &Pen, text_w: f32, room: f32) -> Vec<Row> {
    let most = usize::from(look().max_lines);
    let lines = |text: &str, most: usize| {
        let mut all = crate::menu_view::wrap(text, text_w, &|t| measure(ui, t, pen.text).0);
        if all.len() > most {
            all.truncate(most);
            if let Some(last) = all.last_mut() {
                *last = ui.shorten_in(FACE, &format!("{last}..."), pen.text, text_w);
            }
        }
        all
    };
    let gap = pen.px(pen.s.row_px);
    let lay = |kept: &[usize], cut: &dyn Fn(State) -> usize| {
        let mut y = gap;
        let mut rows = Vec::new();
        for &index in kept {
            let (text, state) = &model.rows[index];
            let lines = lines(text, cut(*state));
            let h = lines.len() as f32 * pen.step();
            rows.push(Row { index, lines, y, h });
            y += h + gap;
        }
        (rows, y)
    };
    let mut kept: Vec<usize> = (0..model.rows.len())
        .filter(|&i| model.rows[i].1 != State::Hidden)
        .collect();
    let short = |s: State| if s == State::Done { 1 } else { most };
    let cuts: [&dyn Fn(State) -> usize; 3] = [&|_| most, &short, &|_| 1];
    for cut in cuts {
        let (rows, h) = lay(&kept, cut);
        if h <= room {
            return rows;
        }
    }
    while !kept.is_empty() {
        let done = kept.iter().position(|&i| model.rows[i].1 == State::Done);
        kept.remove(done.unwrap_or(kept.len() - 1));
        let (rows, h) = lay(&kept, &|_| 1);
        if h <= room && !rows.is_empty() {
            return rows;
        }
    }
    Vec::new()
}

/// What the panel did in a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drawn {
    /// Its plate, where it comes to rest.
    pub at: Option<Rect>,
    /// The head, which takes the click.
    pub head: Rect,
    /// The head was clicked: the list folds or opens.
    pub clicked: bool,
}

/// Draws the panel, or nothing while no objective is shown. It stands in its [`columns`] at the top, under whatever
/// of `above` (the plate in the middle, the messages, the notices) reaches into them, and ends over the blocks at the
/// bottom.
pub fn draw(
    ui: &mut Ui,
    input: &UiInput,
    model: &Objectives,
    hud: &HudLayout,
    folded: bool,
    above: &[Rect],
) -> Drawn {
    // Asked for every one in every frame, so that one that appears is news and one that was there is not.
    let lit = Glide {
        up_ms: look().emphasis_ms,
        down_ms: look().emphasis_ms,
        curve: Curve::Linear,
    };
    let news: Vec<f32> = (model.rows.iter().enumerate())
        .map(|(i, (_, state))| {
            let left = 1.0 - ui.changed(("objective", i as u64), *state as u64, lit);
            // It stands for a while before it dies down.
            (left * 2.0).min(1.0)
        })
        .collect();
    if !model.shown() {
        return Drawn::default();
    }
    let (m, pen) = (material(), Pen::of(hud));
    let (gap, pad) = (pen.px(pen.s.gap_px), pen.px(pen.s.pad_px));
    let head_h = pen.px(pen.s.head_px);
    let (x, right) = columns(hud);

    // The head: the sign that folds, the heading, how many are done, the key.
    let shown = model.rows.iter().filter(|(_, s)| *s != State::Hidden);
    let done = shown.clone().filter(|(_, s)| *s == State::Done).count();
    let count = format!("{done}/{}", shown.count());
    let title = &look().title;
    let side = (pen.small * 0.75).round();
    let count_size = measure(ui, &count, pen.text);
    let title_size = measure(ui, title, pen.small);
    let chip_h = (head_h * 0.62).round();
    let chip_w = model.key.as_ref().map_or(0.0, |k| {
        (measure(ui, k, pen.small).0 + pad).ceil().max(chip_h)
    });
    let title_at = pad + side + (pad * 0.8).round();
    let tail = count_size.0 + if chip_w > 0.0 { chip_w + pad } else { 0.0 } + pad;
    let narrow = (title_at + title_size.0 + 2.0 * pad + tail)
        .ceil()
        .min(right - x);

    let mut y = hud.frame.y + pen.px(hud.metrics.margin_px);
    for r in above.iter().filter(|r| r.right() + gap > x && r.x < right) {
        y = y.max(r.bottom() + gap);
    }
    let map = hud.minimap;
    let floor = [Some(hud.credits), Some(hud.deck), hud.selection_slot]
        .into_iter()
        .chain([map.map(|b| b.block), map.map(|b| b.groups)])
        .flatten()
        .filter(|r| r.right() > x && r.x < right)
        .map(|r| r.y - gap)
        .fold(hud.frame.bottom(), f32::min);
    let mark_px = pen.px(pen.s.mark_px);
    let text_at = pad + mark_px + (pad * 0.8).round();
    let text_w = right - x - text_at - pad;
    let rows = fit(ui, model, &pen, text_w, floor - y - head_h);
    let folded = folded || rows.is_empty();
    let wide = if folded { narrow } else { right - x };
    let foot = rows.last().map(|r| r.y + r.h + pen.px(pen.s.row_px));
    let list = foot.filter(|_| !folded).unwrap_or(0.0);
    let rest = Rect::new(right - wide, y, wide, head_h + list);
    let fold = Glide {
        up_ms: look().fold_ms,
        down_ms: look().fold_ms,
        curve: Curve::CubicOut,
    };
    let h = f64::from(rest.h);
    let h = ui.glide(("objectives high", 0), h, h, fold).round() as f32;
    // It narrows once the list is gone and is wide before the list comes: the rows never stand beside the plate.
    let w = if h > rest.h { right - x } else { rest.w };
    let w = f64::from(w);
    let widen = Glide { up_ms: 0, ..fold };
    let w = ui.glide(("objectives wide", 0), w, w, widen).round() as f32;
    let plate = Rect::new(right - w, y, w, h);
    ui.block_rect(rest);
    ui.painted(plate, &m.text_plate, Cut::None);

    let head = Rect::new(rest.x, y, rest.w, head_h);
    let over = input.cursor.is_some_and(|(cx, cy)| head.contains(cx, cy));
    let clicked = ui.area("objectives", head).released && over;
    let line = pen.scale.round().max(1.0);
    let band = Rect::new(
        plate.x + 2.0 * line,
        y + 2.0 * line,
        plate.w - 4.0 * line,
        head_h - 3.0 * line,
    );
    ui.painted(band, &m.head, Cut::None);
    let glow = |ui: &mut Ui, at: Rect, ink: Color, t: f32| {
        if t > 0.0 {
            let strength = f32::from(look().emphasis_alpha) * t;
            ui.fill(at, ink.with_alpha(strength.round() as u8));
            let bar = Rect::new(at.x, at.y, pen.px(look().emphasis_px), at.h);
            ui.fill(bar, ink.with_alpha((255.0 * t).round() as u8));
        }
    };
    if folded {
        // Nothing but the head can say it.
        let newest = (0..news.len()).max_by(|&a, &b| news[a].total_cmp(&news[b]));
        if let Some(i) = newest {
            glow(ui, band, model.rows[i].1.ink(), news[i]);
        }
    }
    let t = crate::hud_motion::hover(ui, ("objectives head", 0), over);
    let ink = crate::hud_motion::blend(m.ink.dim, m.ink.bone, t);
    let sign = if folded { Sign::Unfold } else { Sign::Fold };
    let sy = (band.y + (band.h - side) * 0.5).round();
    let at = Rect::new((plate.x + pad).round(), sy, side, side);
    stamp(ui, sign, at, ink);
    let at = middle(band, plate.x + title_at, title_size);
    write(ui, at, title, pen.small, m.ink.bone);
    let mut end = plate.right() - pad;
    if let Some(key) = &model.key {
        let cy = (band.y + (band.h - chip_h) * 0.5).round();
        let chip = Rect::new((end - chip_w).round(), cy, chip_w.round(), chip_h);
        ui.painted(chip, &m.chip, Cut::None);
        let size = measure(ui, key, pen.small);
        let at = middle(chip, chip.x + (chip.w - size.0) * 0.5, size);
        write_flat(ui, at, key, pen.small, ink);
        end = chip.x - pad;
    }
    let at = middle(band, end - count_size.0, count_size);
    write(ui, at, &count, pen.text, ink);

    for row in &rows {
        let (_, state) = &model.rows[row.index];
        let top = y + head_h + row.y;
        // A row is there as far as the plate has grown over it.
        let open = ((plate.bottom() - top) / row.h.max(1.0)).clamp(0.0, 1.0);
        if open <= 0.0 {
            continue;
        }
        let mark = ui.mark();
        let half = (pen.px(pen.s.row_px) * 0.5).floor();
        let around = Rect::new(band.x, top - half, band.w, row.h + 2.0 * half);
        let t = news[row.index];
        glow(ui, around, state.ink(), t);
        let first = Rect::new(plate.x, top, plate.w, pen.step());
        let my = (first.y + (first.h - mark_px) * 0.5).round();
        let at = Rect::new((plate.x + pad).round(), my, mark_px, mark_px);
        stamp(ui, state.sign(), at, state.ink());
        // What is behind the player steps back, and stays easy to read.
        let calm = match state {
            State::Open | State::Hidden => m.ink.bone,
            State::Done | State::Failed => m.ink.dim,
        };
        let ink = crate::hud_motion::blend(calm, m.ink.bone, t);
        for (i, text) in row.lines.iter().enumerate() {
            let line = Rect::new(first.x, first.y + i as f32 * pen.step(), first.w, first.h);
            let size = measure(ui, text, pen.text);
            write(
                ui,
                middle(line, plate.x + text_at, size),
                text,
                pen.text,
                ink,
            );
        }
        if open < 1.0 {
            ui.carry(mark, (0.0, 0.0), open);
        }
    }
    Drawn {
        at: Some(rest),
        head,
        clicked,
    }
}

#[cfg(test)]
mod tests;
