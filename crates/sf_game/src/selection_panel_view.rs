//! The selection slot's panel, drawn (WP11.17i part two, painted anew in WP11.17m-1): one thing with its
//! picture, name, health bar and state; a factory's queue as pictures, the front one large; a group as
//! cards with counts. The model is [`crate::selection_panel`]; the places and sizes are `hud.ron`
//! (`panel`), the paint `hud_material.ron`, the pictures layers of the picture array
//! ([`crate::sidebar_pictures`]).
//!
//! [`draw`] makes the plate as high as every block of the HUD and as wide as its content, at the left end
//! of the room it is given, or returns `None` when the parts do not fit: the caller then draws the plain
//! text readout ([`crate::production_view::rows`]), which counts what it leaves out, so nothing goes
//! without a word. Things give way in this order: the picture gets narrower, the lines take their short
//! form (which keeps the price of the next unit), the picture goes, then the command buttons
//! ([`crate::command_view`]). No text is ever cut beside a picture.

use sf_data::hud_look::{Deck, Panel as Sizes};
use sf_data::production_look::ProductionLook;
use sf_sim::Kind;
use sf_ui::{BoxLook, Color, Cut, Rect, Ui};

use crate::command_bar::CommandBar;
use crate::command_view::{self, Grid};
use crate::hud_material::{
    FACE, bar, fill_bar, measure, middle, segments, shipped as material, write, write_flat,
    write_in,
};
use crate::production_view::{Line, Part, Tone, heading, ink, sentence};
use crate::selection_panel::{self, Entry, Group, Livery, One, Panel, Tile};
use crate::sidebar_pictures::{self, Pictures};

/// Everything [`draw`] needs besides the model and the room.
pub struct Draw<'a> {
    /// The thresholds of the health bar.
    pub look: &'a ProductionLook,
    pub sizes: &'a Sizes,
    /// The text sizes and the foot of a tile.
    pub deck: &'a Deck,
    /// The HUD's scale, and the height of every block, physical pixels.
    pub scale: f32,
    pub height: f32,
    pub pictures: Option<Pictures<'a>>,
    /// The readout lines of the factory besides its status and queue: the rally and the next unit.
    pub lines: &'a [Line],
    /// The words of the group's header ("3 selected").
    pub selected_word: &'a str,
    /// The command buttons, and the pointer over them.
    pub commands: Option<&'a CommandBar>,
    pub cursor: Option<(f32, f32)>,
    /// The kind whose portrait stands for a group ([`Group::leader`]).
    pub leader: Option<Kind>,
}

/// What [`draw`] drew: the plate and the places of the command buttons, in the order of their bar; none
/// when they had no room.
pub struct Drawn {
    pub plate: Rect,
    /// Where the quads of its content begin ([`Ui::mark`]).
    pub content: usize,
    pub commands: Vec<Rect>,
}

impl Draw<'_> {
    fn px(&self, v: u16) -> f32 {
        (f32::from(v) * self.scale).round()
    }

    /// A size of text: not rounded, as everywhere in the HUD.
    fn text(&self, v: u16) -> f32 {
        f32::from(v) * self.scale
    }

    fn size(&self, v: (u16, u16)) -> (f32, f32) {
        (self.px(v.0), self.px(v.1))
    }

    /// The space between two texts of one row.
    fn word_gap(&self) -> f32 {
        self.px(self.sizes.pad_px) * 1.5
    }

    /// The layer of `kind` and the tint of its team area: as `livery` has it, or as the player does.
    fn picture(&self, kind: Kind, livery: Option<Livery>) -> Option<(u8, Color)> {
        let p = self.pictures?;
        let (faction, tint) = livery.map_or((p.faction, p.tint), |l| (l.faction, l.tint));
        p.set.layer(faction, kind).map(|layer| (layer, tint))
    }

    /// 3, 2 or 1 for good, worn and low, by the thresholds of the bar's colours: how many thirds of its bed the pip
    /// of a unit fills, so the colour is not the only sign.
    fn grade(&self, permille: u16) -> u8 {
        let s = &self.look.selection;
        1 + u8::from(permille >= s.low_permille) + u8::from(permille >= s.mid_permille)
    }

    fn health(&self, permille: u16) -> &'static BoxLook {
        let s = &self.look.selection;
        material().health(permille, (s.mid_permille, s.low_permille))
    }
}

/// Draws `panel` in `area`, on its lower left corner; `None` when it does not fit (nothing is drawn
/// then), else what was drawn.
pub fn draw(ui: &mut Ui, panel: &Panel, area: Rect, d: &Draw) -> Option<Drawn> {
    match panel {
        Panel::One(one) => draw_one(ui, one, area, d),
        Panel::Group(group) => draw_group(ui, group, area, d),
    }
}

/// How high the well of a portrait is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Well {
    /// As the picture at its width, so that nothing of it is cut off.
    Whole,
    /// As the plate has room, whatever its width: the picture covers it, cut at its sides.
    Filled,
}

/// The portrait of `(layer, tint)` in its frame at the left of the plate `at`, `w` wide.
fn portrait(ui: &mut Ui, at: Rect, (w, well): (f32, Well), (layer, tint): (u8, Color), d: &Draw) {
    let Some(p) = d.pictures else { return };
    let (m, pad) = (material(), d.px(d.sizes.pad_px));
    let most = d.px(d.sizes.portrait_px.1).min(at.h - 2.0 * pad);
    let own = p.set.portrait_height(layer, w);
    let h = own
        .filter(|_| well == Well::Whole)
        .unwrap_or(most)
        .min(most);
    let well = Rect::new(at.x + pad, at.y + pad, w, h);
    ui.painted(well, &m.well, Cut::None);
    sidebar_pictures::draw_portrait(ui, well, p.set, layer, tint);
    ui.painted(well, &m.well_edge, Cut::None);
}

/// The widths a portrait may have, the widest first.
fn portrait_widths(d: &Draw) -> impl Iterator<Item = f32> {
    let s = d.sizes;
    let widths = (s.portrait_min_px..=s.portrait_px.0).rev().step_by(4);
    widths.map(move |w| d.px(w))
}

/// The plate `width` wide in `area`.
fn plate(ui: &mut Ui, area: Rect, width: f32, d: &Draw) -> Rect {
    let h = d.height.min(area.h);
    let at = Rect::new(area.x, area.bottom() - h, width.min(area.w), h);
    ui.block_rect(at);
    ui.painted(at, &material().block, Cut::None);
    at
}

/// The lines of a single thing: what stands over its queue, and what stands under it.
///
/// Over a factory's command buttons there is one place for both: the unit on offer and that a rally point is
/// set stand beside the status. Where there is no room for the last it is in its button's tooltip (`Ask::rally`).
/// The narrowest plate with buttons leaves the foot out (`Ask::foot`).
fn one_lines(one: &One, d: &Draw, ask: Ask) -> [Vec<Line>; 2] {
    let mut head = Vec::new();
    let mut say = |text: &String, tone| head.push(Line::new(Part::Status, text.clone(), tone));
    if let Some(tag) = &one.tag {
        say(tag, Tone::Plain);
    }
    if let Some(other) = &one.other {
        let tone = match other.hostile {
            true => Tone::Warn,
            false => Tone::Plain,
        };
        say(&other.word, tone);
    }
    if let Some(state) = &one.state {
        say(state, Tone::Plain);
    }
    head.extend(one.queue.iter().map(|q| q.status.clone()));
    let foot = d.lines.iter().filter(|l| l.part == Part::Foot);
    if !ask.foot {
        return [head, Vec::new()];
    }
    if ask.buttons && !units_at_factory(one, d) {
        let rally = &crate::hud_layout::shipped_look().words.factory.rally_set;
        head.extend(foot.filter(|l| ask.rally || l.text != *rally).cloned());
        return [head, Vec::new()];
    }
    [head, foot.cloned().collect()]
}

/// One row of words, with the tone of each.
type Row = Vec<(String, Tone)>;

/// The texts of `lines` in rows of at most `room` pixels, as many beside each other as fit, in their
/// short form with `brief`. `None` when one alone is wider than the room.
fn flow(ui: &Ui, lines: &[Line], brief: bool, room: f32, d: &Draw) -> Option<Vec<Row>> {
    let (px, gap) = (d.text(d.sizes.text_px), d.word_gap());
    let mut rows: Vec<Row> = Vec::new();
    let mut taken = 0.0;
    for line in lines {
        let text = match (brief, &line.brief) {
            (true, Some(short)) => sentence(short),
            _ => sentence(&line.text),
        };
        let w = measure(ui, &text, px).0;
        if w > room {
            return None;
        }
        match rows.last_mut().filter(|_| taken + gap + w <= room) {
            Some(row) => {
                row.push((text, line.tone));
                taken += gap + w;
            }
            None => {
                rows.push(vec![(text, line.tone)]);
                taken = w;
            }
        }
    }
    Some(rows)
}

/// How a single thing's plate is laid out.
struct OnePlan {
    /// The width of the picture; `None` = no picture.
    picture: Option<f32>,
    rows: [Vec<Row>; 2],
    /// The width of the words, and of the whole plate.
    words_w: f32,
    /// The width of the name and the bar, which stand over buttons right of the words.
    name_w: f32,
    plate_w: f32,
    /// The command buttons: at the foot of the words, or with [`units_at_factory`] right of them.
    buttons: Option<Grid>,
}

fn health_text(one: &One) -> Option<(String, String)> {
    one.health
        .map(|(hp, max)| (hp.to_string(), format!(" / {max}")))
}

/// The size of a thing's heading: the full size, or smaller (down to `name_min_px`) where the capitals and the health
/// figures would not fit `room`, so that the picture does not have to give way for a name a little too wide.
fn name_px(ui: &Ui, one: &One, d: &Draw, room: f32) -> f32 {
    let full = d.text(d.sizes.name_px);
    let least = d.text(d.sizes.name_min_px).min(full);
    let words = heading(&one.name);
    let health = health_room(ui, one, d);
    let mut px = full;
    while px > least && measure(ui, &words, px).0 + health > room {
        px = (px - 0.5).max(least);
    }
    px
}

/// The width of the health figures and the space before them; 0 without any.
fn health_room(ui: &Ui, one: &One, d: &Draw) -> f32 {
    let px = d.text(d.sizes.text_px);
    health_text(one).map_or(0.0, |(hp, max)| {
        measure(ui, &hp, px).0 + measure(ui, &max, px).0 + d.px(d.sizes.pad_px)
    })
}

/// How many of `n` queued items have a place in `room`, the front one large; the last place counts the
/// rest when they do not all fit.
fn queue_places(n: usize, room: f32, d: &Draw) -> usize {
    let (front, next, gap) = (
        d.px(d.sizes.front_px.0),
        d.px(d.sizes.next_px.0),
        d.px(d.sizes.next_gap_px),
    );
    if n == 0 || room < front {
        return 0;
    }
    n.min(1 + ((room - front) / (next + gap)).floor() as usize)
}

/// How [`fit_one`] is asked to lay a plate out: with a picture this wide (or without one), its lines short,
/// with the command buttons.
#[derive(Clone, Copy)]
struct Ask {
    picture: Option<f32>,
    brief: bool,
    buttons: bool,
    /// With the unit on offer and the rally point.
    foot: bool,
    /// Over a factory's buttons with the words that a rally point is set.
    rally: bool,
}

/// The plate as `ask` has it; `None` when the parts do not fit.
fn fit_one(ui: &Ui, one: &One, area: Rect, d: &Draw, ask: Ask) -> Option<OnePlan> {
    let Ask { picture, brief, .. } = ask;
    let lines = &one_lines(one, d, ask);
    let s = d.sizes;
    let pad = d.px(s.pad_px);
    let queue = one.queue.as_ref().map_or(0, |q| q.tiles.len());
    let side = picture.map_or(0.0, |w| w + d.px(s.portrait_gap_px));
    // A factory takes the whole slot; anything else no more than its own words.
    let most = match one.queue {
        Some(_) => area.w,
        None => area.w.min(d.px(s.unit_px.1)),
    };
    let beside = 2.0 * pad + d.px(s.side_px);
    let whole = most - beside - side;
    // The units' buttons in a factory's plate stand right of the words, as beside a group's cards; they take
    // no more than two fifths of the room, or their least width.
    let c = &s.commands;
    let aside = match d
        .commands
        .filter(|_| ask.buttons && units_at_factory(one, d))
    {
        Some(bar) => {
            let columns = f32::from(sf_data::hud_look::Commands::COLUMNS);
            let least = columns * (d.px(c.min_width_px) + d.px(c.gap_px));
            let grid = Grid::new(bar, c.group_px, (whole * 0.4).max(least), c, d.scale)?;
            if d.px(s.card_at_px) + grid.height() + pad > d.height.min(area.h) {
                return None;
            }
            Some(grid)
        }
        None => None,
    };
    let room = whole - aside.map_or(0.0, |g| g.width() + d.px(c.beside_px));
    let name_w = {
        let px = name_px(ui, one, d, whole);
        measure(ui, &heading(&one.name), px).0 + health_room(ui, one, d)
    };
    if room <= 0.0 || (picture.is_some() && name_w > whole) {
        return None;
    }
    let rows = [
        flow(ui, &lines[0], brief, room, d)?,
        flow(ui, &lines[1], brief, room, d)?,
    ];
    let grid = |room: f32| {
        let size = if queue_shown(one) {
            c.factory_px
        } else {
            c.unit_px
        };
        Grid::new(d.commands?, size, room, c, d.scale)
    };
    let widest = match ask.buttons && aside.is_none() {
        true => Some(grid(room)?),
        false => None,
    };
    let row = d.px(s.row_px);
    let gap = d.px(s.queue_gap_px);
    let mut h = d.px(s.row_at_px) + (rows[0].len() + rows[1].len()) as f32 * row + pad;
    // Under the words, or in a factory's plate under the place of its queue, which is kept without one.
    if let Some(grid) = &widest {
        h += grid.height();
        if queue_shown(one) && queue == 0 {
            h += d.px(s.front_px.1) + 2.0 * gap;
        }
    }
    if queue > 0 {
        h += d.px(s.front_px.1) + 2.0 * gap;
        // The picture gives way before the queue is no more than its front and a number; and there is
        // always a place for that number.
        let least = if picture.is_some() { 4 } else { 2 };
        if queue_places(queue, room, d) < queue.min(least) {
            return None;
        }
    }
    if h > d.height.min(area.h) {
        return None;
    }
    let text_px = d.text(s.text_px);
    let wide = |row: &Row| -> f32 {
        let texts: f32 = row.iter().map(|(t, _)| measure(ui, t, text_px).0).sum();
        texts + (row.len() - 1) as f32 * d.word_gap()
    };
    let buttons_w = widest.map_or(0.0, |g| g.width());
    let longest = rows
        .iter()
        .flatten()
        .map(wide)
        .fold(name_w.max(buttons_w), f32::max);
    let plate_w = match one.queue {
        Some(_) => most,
        None => (longest + side + beside)
            .ceil()
            .clamp(d.px(s.unit_px.0).min(most), most),
    };
    let words_w = plate_w - beside - side - (whole - room);
    Some(OnePlan {
        picture,
        rows,
        words_w,
        name_w: plate_w - beside - side,
        plate_w,
        buttons: aside.or_else(|| widest.and_then(|_| grid(words_w))),
    })
}

/// Whether the buttons in a factory's plate are those of units that are selected with it.
fn units_at_factory(one: &One, d: &Draw) -> bool {
    queue_shown(one) && d.commands.is_some_and(|bar| !bar.factory)
}

/// Whether the plate is a factory's, with a place for a queue.
fn queue_shown(one: &One) -> bool {
    one.queue.is_some()
}

/// How a single thing's plate is laid out: with the widest picture everything stands beside; then with
/// the short lines; then without the words of the rally point; then without a picture; then without the unit on
/// offer; then all of that again without the command buttons, whose keys work as ever.
fn plan_one(ui: &Ui, one: &One, area: Rect, d: &Draw, pictured: bool) -> Option<OnePlan> {
    let widths: Vec<f32> = match pictured {
        true => portrait_widths(d).collect(),
        false => Vec::new(),
    };
    let widths = &widths;
    // The words of the rally point go before the picture does.
    let forms = [(false, true), (true, true), (false, false), (true, false)];
    let ways = |buttons: bool| {
        let pictured = forms
            .into_iter()
            .flat_map(move |form| widths.iter().map(move |&w| (Some(w), form)));
        let ask = move |(picture, (brief, rally))| Ask {
            picture,
            brief,
            buttons,
            foot: true,
            rally,
        };
        pictured.chain(forms.map(|form| (None, form))).map(ask)
    };
    let with = ways(true).filter(|_| d.commands.is_some());
    let bare = Ask {
        picture: None,
        brief: true,
        buttons: true,
        foot: false,
        rally: false,
    };
    let bare = d.commands.map(|_| bare);
    with.chain(bare)
        .chain(ways(false))
        .find_map(|ask| fit_one(ui, one, area, d, ask))
}

fn draw_one(ui: &mut Ui, one: &One, area: Rect, d: &Draw) -> Option<Drawn> {
    let (m, s) = (material(), d.sizes);
    let picture = one.livery.and_then(|l| d.picture(one.kind, Some(l)));
    let plan = plan_one(ui, one, area, d, picture.is_some())?;
    let at = plate(ui, area, plan.plate_w, d);
    let content = ui.mark();
    let pad = d.px(s.pad_px);
    let mut x = at.x + pad;
    if let (Some(w), Some(shown)) = (plan.picture, picture) {
        portrait(ui, at, (w, Well::Whole), shown, d);
        x += w + d.px(s.portrait_gap_px);
    }
    let w = plan.words_w;

    // The name left, the health figures right, on one line; the bar under them.
    let text_px = d.text(s.text_px);
    let head_w = plan.name_w;
    let name_px = name_px(ui, one, d, head_w);
    let room = (head_w - health_room(ui, one, d)).max(0.0);
    let name = ui.shorten_in(FACE, &heading(&one.name), name_px, room);
    let (_, name_h) = measure(ui, &name, name_px);
    let line = Rect::new(x, at.y + d.px(s.name_at_px), head_w, name_h);
    let colour = match &one.other {
        Some(other) if other.hostile => m.ink.rust,
        _ => m.ink.bone,
    };
    write(ui, (x, line.y), &name, name_px, colour);
    if let (Some((hp, max)), Some(v)) = (health_text(one), one.health) {
        let (hp_w, h) = measure(ui, &hp, text_px);
        let max_w = measure(ui, &max, text_px).0;
        let to = middle(line, line.right() - max_w - hp_w, (hp_w, h));
        write(ui, to, &hp, text_px, m.ink.bone);
        write(ui, (to.0 + hp_w, to.1), &max, text_px, m.ink.dim);
        let rect = Rect::new(x, at.y + d.px(s.bar_at_px), head_w, d.px(s.bar_px).max(1.0));
        let permille = selection_panel::permille(u64::from(v.0), u64::from(v.1));
        let parts = segments(v.1, s.segment_hp, s.segments_max);
        ui.painted(rect, &m.bar_bed, Cut::None);
        let shown = match one.id {
            Some(id) => health_now(ui, rect, id, permille),
            None => permille,
        };
        fill_bar(ui, rect, shown, d.health(permille), parts);
    }

    let mut y = at.y + d.px(s.row_at_px);
    y = draw_flow(ui, &plan.rows[0], (x, y), d);
    if let Some(q) = one.queue.as_ref().filter(|q| !q.tiles.is_empty()) {
        y += d.px(s.queue_gap_px);
        draw_queue(ui, &q.tiles, (x, y), w, d);
        y += d.px(s.front_px.1) + d.px(s.queue_gap_px);
    }
    draw_flow(ui, &plan.rows[1], (x, y), d);
    let commands = match (&plan.buttons, d.commands) {
        (Some(grid), Some(bar)) => {
            let to = match units_at_factory(one, d) {
                true => (
                    at.right() - pad - d.px(s.side_px) - grid.width(),
                    at.y + d.px(s.card_at_px),
                ),
                false => (x, at.bottom() - pad - grid.height()),
            };
            command_view::draw(ui, bar, grid, to, &s.commands, d.scale, d.cursor)
        }
        _ => Vec::new(),
    };
    Some(Drawn {
        plate: at,
        content,
        commands,
    })
}

/// The health of `id` as its bar shows it, on its way to `permille`; what the last hit took stands beside it for a
/// moment, in its own colour.
fn health_now(ui: &mut Ui, rect: Rect, id: sf_sim::EntityId, permille: u16) -> u16 {
    let motion = crate::hud_motion::shipped();
    let which = (u64::from(id.index()) << 32) | u64::from(id.generation());
    let to = f64::from(permille);
    let shown = ui.glide(("health", which), to, to, motion.health);
    let t = motion.trail;
    let trail = ui.trail(("health trail", which), to, t.hold_ms, t.ms);
    let x = |v: f64| (rect.x + rect.w * v as f32 / 1000.0).round();
    let (from, end) = (x(shown), x(trail));
    ui.fill(Rect::new(from, rect.y, end - from, rect.h), t.color);
    shown.round() as u16
}

/// The rows of [`flow`] from `at` down; the place under them.
fn draw_flow(ui: &mut Ui, rows: &[Row], at: (f32, f32), d: &Draw) -> f32 {
    let (px, row) = (d.text(d.sizes.text_px), d.px(d.sizes.row_px));
    let mut y = at.1;
    for texts in rows {
        let mut x = at.0;
        for (text, tone) in texts {
            let size = measure(ui, text, px);
            let line = Rect::new(x, y, size.0, row);
            write(ui, middle(line, x, size), text, px, ink(*tone));
            x += size.0 + d.word_gap();
        }
        y += row;
    }
    y
}

/// A tile of the panel in `rect`: the picture of `kind` as the player has it, or its name in it when
/// there is none.
fn picture(ui: &mut Ui, rect: Rect, kind: Kind, name: &str, d: &Draw) {
    let m = material();
    let line = d.scale.round().max(1.0);
    ui.painted(rect, &m.tile, Cut::None);
    match d.picture(kind, None) {
        Some((layer, tint)) => {
            sidebar_pictures::draw(ui, rect.inset(line), layer, tint, &m.tile_framing);
        }
        None => {
            let px = d.text(d.deck.why_px);
            let room = rect.w - 4.0 * line;
            let label = ui.shorten_in(FACE, &sentence(name), px, room);
            write_in(ui, rect, &label, px, m.ink.bone);
        }
    }
}

/// The queue from `at`: the front item large, with its percent and its bar; the others small, in order;
/// the last place says how many are left when they do not all have one.
fn draw_queue(ui: &mut Ui, tiles: &[Tile], at: (f32, f32), room: f32, d: &Draw) {
    let (m, s) = (material(), d.sizes);
    let (front, next, gap) = (d.size(s.front_px), d.size(s.next_px), d.px(s.next_gap_px));
    let places = queue_places(tiles.len(), room, d).max(1);
    let shown = match places < tiles.len() {
        true => places.saturating_sub(1).max(1),
        false => places,
    };
    let small = |i: usize| {
        let x = at.0 + front.0 + gap + (i - 1) as f32 * (next.0 + gap);
        Rect::new(x, at.1 + front.1 - next.1, next.0, next.1)
    };
    let line = d.scale.round().max(1.0);
    for (i, tile) in tiles.iter().take(shown).enumerate() {
        if i > 0 {
            picture(ui, small(i), tile.kind, &tile.name, d);
            ui.painted(small(i), &m.tile_edge, Cut::None);
            continue;
        }
        let rect = Rect::new(at.0, at.1, front.0, front.1);
        picture(ui, rect, tile.kind, &tile.name, d);
        if let Some(permille) = tile.permille {
            let key = ("queue", u64::from(tile.kind.0));
            let shown = crate::hud_motion::progress(ui, key, permille);
            m.tile_sweep.draw(ui, rect.inset(line), shown, tile.waits);
            let px = d.text(d.deck.percent_px);
            let ink = if tile.waits { m.ink.rust } else { m.ink.figure };
            // On a chip, as on a tile of the deck: what is done of the picture has no veil over it.
            let text = format!("{}%", permille / 10);
            let (tw, th) = measure(ui, &text, px);
            let pad = d.px(4);
            let ((cx, cy), wide) = (rect.center(), (tw + 2.0 * pad).round());
            let chip = Rect::new(
                (cx - wide * 0.5).round(),
                (cy - th * 0.5).round(),
                wide,
                th.round(),
            );
            ui.painted(chip, &m.chip, Cut::None);
            write_flat(ui, middle(chip, chip.x + pad, (tw, th)), &text, px, ink);
            let h = d.px(d.deck.bar_height_px).max(1.0);
            let foot = rect.inset(line);
            let b = Rect::new(foot.x, foot.bottom() - h, foot.w, h);
            ui.painted(b, &m.tile_bar_bed, Cut::None);
            let fill = if tile.waits { &m.bar_low } else { &m.bar_good };
            fill_bar(ui, b, shown, fill, 1);
        }
        ui.painted(rect, &m.tile_edge, Cut::None);
    }
    if tiles.len() > shown {
        rest(ui, small(shown), tiles.len() - shown, d);
    }
}

/// The place that counts what has none: "+4".
fn rest(ui: &mut Ui, rect: Rect, left: usize, d: &Draw) {
    ui.painted(rect, &material().well, Cut::None);
    let px = d.text(d.sizes.text_px);
    write_in(ui, rect, &format!("+{left}"), px, material().ink.dim);
}

/// The width of a card and how many have a place in `room`: at their largest, or, beside the command
/// buttons (`narrow`), as narrow as all the kinds need, down to the least.
fn cards_in(room: f32, kinds: usize, narrow: bool, d: &Draw) -> (f32, usize) {
    let s = d.sizes;
    let (card, gap) = (d.px(s.card_px.0), d.px(s.card_gap_px));
    let of = |n: usize| ((room + gap) / n.max(1) as f32 - gap).floor();
    let fit = |w: f32| ((room + gap) / (w + gap)).floor().max(0.0) as usize;
    if !narrow {
        return (card, fit(card));
    }
    let places = fit(d.px(s.card_min_px)).min(kinds);
    (card.min(of(places)), places)
}

/// A group: a card for each kind and, right of them, the command buttons. The buttons get narrower and then go
/// before a group of several kinds shows fewer than two cards. Left of the cards stands the portrait of the most
/// numerous kind, in the room they leave ([`group_portrait`]), as high as the plate has room.
fn draw_group(ui: &mut Ui, group: &Group, area: Rect, d: &Draw) -> Option<Drawn> {
    let (m, s) = (material(), d.sizes);
    let gap = d.px(s.card_gap_px);
    let pad = d.px(s.pad_px) + d.px(s.side_px);
    let n = group.entries.len();
    let c = &s.commands;
    let beside = d.px(c.beside_px);
    let least = n.min(2) as f32 * (d.px(s.card_min_px) + gap) - gap;
    let room = area.w - 2.0 * pad;
    let grid = d
        .commands
        .and_then(|bar| Grid::new(bar, c.group_px, room - least - beside, c, d.scale));
    let taken = grid.map_or(0.0, |g| g.width() + beside);
    let (card_w, fit) = cards_in(room - taken, n, grid.is_some(), d);
    let card = (card_w, d.px(s.card_px.1));
    if fit == 0 || fit < n.min(2) || d.px(s.card_at_px) + card.1 > area.h.min(d.height) {
        return None;
    }
    let places = n.min(fit);
    let of = d.leader.and_then(|kind| d.picture(kind, None));
    let beside_portrait = of
        .filter(|_| places == n)
        .and_then(|_| group_portrait(room - taken, n, card.0, d));
    let (face, card) = match beside_portrait {
        Some((face, narrow)) => (Some(face), (narrow, card.1)),
        None => (None, card),
    };
    let left = face.map_or(0.0, |w| w + d.px(s.portrait_gap_px));
    let header_px = d.text(s.name_px);
    let header = heading(&format!("{} {}", group.total, d.selected_word));
    let header = ui.shorten_in(FACE, &header, header_px, room - left);
    let cards = places as f32 * (card.0 + gap) - gap;
    let w = (cards + taken).max(measure(ui, &header, header_px).0) + left + 2.0 * pad;
    // Beside the buttons the plate is no wider than its content, so no gap opens before them.
    let least = grid.map_or(d.px(s.unit_px.0), |_| 0.0);
    let at = plate(ui, area, w.max(least), d);
    let content = ui.mark();
    if let (Some(w), Some(shown)) = (face, of) {
        portrait(ui, at, (w, Well::Filled), shown, d);
    }
    // The heading on a band of its own, from the picture to the plate's edge.
    let (edge, x) = (d.px(s.pad_px), at.x + pad + left);
    let from = x - d.px(5).min(pad);
    let band = Rect::new(
        from,
        at.y + edge,
        at.right() - edge - from,
        d.px(s.card_at_px) - 2.0 * edge,
    );
    ui.painted(band, &m.head, Cut::None);
    let size = measure(ui, &header, header_px);
    write(ui, middle(band, x, size), &header, header_px, m.ink.bone);
    let place = |i: usize| {
        let x = at.x + pad + left + i as f32 * (card.0 + gap);
        Rect::new(x, at.y + d.px(s.card_at_px), card.0, card.1)
    };
    // When the kinds do not all have a place the last one stands for the rest.
    let shown = if n > places { places - 1 } else { places };
    for (i, e) in group.entries.iter().take(shown).enumerate() {
        draw_card(ui, place(i), e, d);
    }
    if n > shown {
        let left: u32 = group.entries[shown..].iter().map(|e| e.count).sum();
        rest(ui, place(shown), left as usize, d);
    }
    let commands = match (&grid, d.commands) {
        (Some(grid), Some(bar)) => {
            let x = at.right() - pad - grid.width();
            let to = (x, at.y + d.px(s.card_at_px));
            command_view::draw(ui, bar, grid, to, c, d.scale, d.cursor)
        }
        _ => Vec::new(),
    };
    Some(Drawn {
        plate: at,
        content,
        commands,
    })
}

/// The width of the portrait beside the `n` cards of a group in `room`, and of the cards then: as wide as it may be
/// where the cards stay `card` wide; else at its narrowest, with the cards narrower but all of them there. `None`
/// where that has no room: the portrait goes before a card does.
fn group_portrait(room: f32, n: usize, card: f32, d: &Draw) -> Option<(f32, f32)> {
    let s = d.sizes;
    let (gap, beside) = (d.px(s.card_gap_px), d.px(s.portrait_gap_px));
    let cards = |w: f32| ((room - w - beside + gap) / n as f32 - gap).floor();
    if let Some(w) = portrait_widths(d).find(|&w| cards(w) >= card) {
        return Some((w, card));
    }
    let least = d.px(s.portrait_min_px);
    (cards(least) >= d.px(s.card_min_px)).then(|| (least, cards(least)))
}

/// A pip for each of `units` (permille, the best first) in `rect`: equal ones side by side are one box.
fn draw_pips(ui: &mut Ui, rect: Rect, units: &[u16], d: &Draw) {
    let pitch = rect.w / units.len() as f32;
    ui.painted(rect, &material().bar_bed, Cut::None);
    let mut from = 0;
    for run in units.chunk_by(|a, b| d.grade(*a) == d.grade(*b)) {
        let h = (rect.h * f32::from(d.grade(run[0])) / 3.0).round();
        let x = rect.x + from as f32 * pitch;
        let at = Rect::new(x, rect.bottom() - h, run.len() as f32 * pitch, h);
        ui.painted_ex(at, d.health(run[0]), Cut::None, pitch, 255);
        from += run.len();
    }
}

/// One kind of a group in the gold edge of what is chosen: its picture, how many, the name where it fits whole, and a pip for each unit; of
/// more than `pips_max` the health of all of them together.
fn draw_card(ui: &mut Ui, rect: Rect, e: &Entry, d: &Draw) {
    let (m, s) = (material(), d.sizes);
    let line = d.scale.round().max(1.0);
    let inset = d.px(d.deck.text_inset_px);
    picture(ui, rect, e.kind, &e.name, d);
    let half = rect.center().1.round();
    let foot = Rect::new(
        rect.x + line,
        half,
        rect.w - 2.0 * line,
        rect.bottom() - line - half,
    );
    ui.painted(foot, &m.tile_foot, Cut::None);
    ui.painted(rect, &m.card_edge, Cut::None);
    let count = format!("{}x", e.count);
    let px = d.text(d.deck.count_px);
    let (w, h) = measure(ui, &count, px);
    let pad = d.px(4);
    let chip = Rect::new(
        (rect.right() - 3.0 * pad - w).round(),
        rect.y + pad,
        (w + 2.0 * pad).round(),
        h.round(),
    );
    ui.painted(chip, &m.chip, Cut::None);
    write_flat(ui, (chip.x + pad, chip.y), &count, px, m.ink.figure);
    let pips = (1..=usize::from(s.pips_max)).contains(&e.units.len());
    let bar_h = match pips {
        true => d.px(s.pip_px).max(3.0),
        false => (f32::from(s.bar_px) * d.scale * 0.6).round().max(1.0),
    };
    let at = Rect::new(
        rect.x + inset,
        rect.bottom() - inset - bar_h,
        rect.w - 2.0 * inset,
        bar_h,
    );
    if pips {
        draw_pips(ui, at, &e.units, d);
    } else {
        let permille = selection_panel::permille(e.hp, e.max_hp);
        bar(ui, at, permille, d.health(permille), 1);
    }
    let look = crate::sidebar_view::shipped_look();
    let name = crate::sidebar_view::tile_name(&e.name, look);
    let px = d.text(d.deck.name_px);
    let (w, h) = measure(ui, &name, px);
    if w <= at.w && d.picture(e.kind, None).is_some() {
        let y = (at.y - h - pad * 0.5).round();
        write(ui, (at.x, y), &name, px, m.ink.bone);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bar's colour by the thresholds of the shipped file; the figures over the bar say the same,
    /// so the colour is not the only sign.
    #[test]
    fn the_health_bar_is_green_amber_or_red_by_the_shipped_thresholds() {
        let s = ProductionLook::embedded().selection;
        let m = material();
        for (permille, want) in [
            (1000, &m.bar_good),
            (600, &m.bar_good),
            (599, &m.bar_mid),
            (250, &m.bar_mid),
            (249, &m.bar_low),
            (0, &m.bar_low),
        ] {
            let got = m.health(permille, (s.mid_permille, s.low_permille));
            assert_eq!(got, want, "{permille}");
        }
    }

    /// The percent on the front item of the queue reads over a part of the picture that is done, where no veil
    /// lies: on the lightest patch any picture has round its middle, in the ink of one that is built and of one that
    /// waits, 4.5 : 1. What lies under the percent is read from the frame.
    #[test]
    fn the_percent_of_the_queue_reads_on_the_lightest_picture() {
        use crate::sidebar_view::tests::{assets, light_under, lightest_patch};
        use sf_ui::theme::{contrast_x100, luminance_srgb};
        let m = material();
        let look = ProductionLook::embedded();
        let hud = crate::hud_layout::shipped_look();
        for (sizes, deck) in [
            (&hud.full.panel, &hud.full.deck),
            (&hud.compact.panel, &hud.compact.deck),
        ] {
            let mut ui = Ui::new(sf_ui::UiConfig::default());
            let set = sidebar_pictures::PictureSet::load(&assets(), &mut ui).unwrap();
            let lightest = lightest_patch(&ui, (0.25, 0.25, 0.75, 0.75));
            let d = Draw {
                look: &look,
                sizes,
                deck,
                scale: 1.0,
                height: 220.0,
                pictures: None,
                lines: &[],
                selected_word: "selected",
                commands: None,
                cursor: None,
                leader: None,
            };
            assert_eq!(set.len(), 47);
            for (waits, ink) in [(false, m.ink.figure), (true, m.ink.rust)] {
                ui.record_texts();
                ui.begin_frame(sf_ui::UiInput::default(), (400, 300), 1.0);
                let tile = Tile {
                    kind: Kind(0),
                    name: "rifleman".to_owned(),
                    permille: Some(800),
                    waits,
                };
                draw_queue(&mut ui, &[tile], (20.0, 20.0), 300.0, &d);
                let (_, at) = ui.texts().find(|(t, _)| *t == "80%").expect("the percent");
                let chips = ui.boxes_of(&m.chip);
                let on_chip = chips.iter().any(|c| {
                    c.x <= at.x && at.right() <= c.right() && c.y <= at.y + 1.0 && c.h + 1.0 >= at.h
                });
                let ground = match on_chip {
                    true => light_under(&m.chip, lightest),
                    false => lightest,
                };
                let got = contrast_x100(luminance_srgb(ink), ground);
                assert!(got >= 450, "waits {waits}: {got} hundredths");
            }
        }
    }
}
