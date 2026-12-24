//! Drawing the build deck with the credits mounted on it, and reading its clicks
//! (WP11.1, the deck of WP11.17i, painted anew in WP11.17m-1, `docs/rules/hud.md`). The model
//! ([`SidebarModel`]) says what to show, the layout ([`crate::sidebar_layout`], on
//! [`crate::hud_layout`]) where; this builds the quads on the UI and turns a press on a tab, a rail
//! button or an item into a state change or an [`Action`]. The words are `assets/config/sidebar.ron`
//! ([`sf_data::sidebar_look`]), the sizes `assets/config/hud.ron`, the materials and the inks
//! `assets/config/hud_material.ron` ([`crate::hud_material`]).
//!
//! The deck and the credits are blocking blocks: a click anywhere on them is the UI's, so it never
//! reaches the map (no selection box, no order behind it). A press acts when the button goes down, as
//! the genre does.

use sf_data::hud_look::Metrics;
use sf_data::money_look::MoneyLook;
use sf_data::sidebar_look::SidebarLook;
use sf_ui::{BoxLook, Color, Cut, Rect, Sign, Ui, UiInput};

use crate::hud_layout::HudLayout;
use crate::hud_material::{
    fill_bar, framed_block, measure, middle, shipped as material, stamp, write, write_flat,
    write_in,
};
use crate::hud_motion;
use crate::money_view;
use crate::production_view::sentence;
use crate::repair_mode::ToolMode;
use crate::sidebar::{Action, Button, Item, SidebarModel, Tab, Waiting};
use crate::sidebar_layout::{self, Hit, Layout};
use crate::sidebar_pictures::{self, Pictures};

/// The shipped look, read once.
pub fn shipped_look() -> &'static SidebarLook {
    static LOOK: std::sync::OnceLock<SidebarLook> = std::sync::OnceLock::new();
    LOOK.get_or_init(SidebarLook::embedded)
}

/// What the sidebar remembers between frames: the tab that is shown and the first row of items.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct SidebarState {
    /// The tab that is shown.
    pub tab: Tab,
    /// The first row of items that is shown.
    pub scroll: usize,
}

impl Default for SidebarState {
    fn default() -> Self {
        SidebarState {
            tab: Tab::Structures,
            scroll: 0,
        }
    }
}

/// The name of an item as its tile shows it: the short one of `sidebar.ron` where it has one, else its
/// own with a capital.
pub fn tile_name(name: &str, look: &SidebarLook) -> String {
    look.short_name(name)
        .map_or_else(|| sentence(name), str::to_owned)
}

/// The strip along the lower edge of a tile that carries its name, inside the outer line.
pub(crate) fn strip_rect(lay: &Layout, tile: Rect) -> Rect {
    let inner = tile.inset(lay.scale.round().max(1.0));
    let h = lay.parts.strip_h.min(inner.h);
    Rect::new(inner.x, inner.bottom() - h, inner.w, h)
}

/// The progress bar of a tile: on top of the strip.
pub fn bar_rect(lay: &Layout, tile: Rect) -> Rect {
    let strip = strip_rect(lay, tile);
    let h = lay.parts.bar_h;
    Rect::new(strip.x, strip.y - h, strip.w, h)
}

/// What one frame of the deck is drawn with.
struct Pen<'a> {
    lay: &'a Layout,
    metrics: &'a Metrics,
    look: &'a SidebarLook,
    cursor: Option<(f32, f32)>,
}

impl Pen<'_> {
    /// A size of the files at the HUD's scale.
    fn px(&self, v: u16) -> f32 {
        f32::from(v) * self.lay.scale
    }

    fn over(&self, r: Rect) -> bool {
        self.cursor.is_some_and(|(x, y)| r.contains(x, y))
    }
}

/// The two data files the sidebar is drawn from.
#[derive(Copy, Clone, Debug)]
pub struct Looks<'a> {
    /// `sidebar.ron`.
    pub look: &'a SidebarLook,
    /// `money_look.ron`: the word and the colours of the credits.
    pub money: &'a MoneyLook,
}

/// What a caller that has no HUD layout ([`frame`], [`frame_with_pictures`]) says besides the model.
#[derive(Copy, Clone, Debug)]
pub struct Setup<'a> {
    /// `sidebar.ron`.
    pub look: &'a SidebarLook,
    /// `money_look.ron`: the word and the colours of the credits.
    pub money: &'a MoneyLook,
    /// The width of the edge-scroll band (`input.ron`), in physical pixels.
    pub edge_band_px: f32,
    /// The scene has a minimap block (and with it a selection slot beside it).
    pub minimap: bool,
}

/// Builds the deck on `ui` for this frame and returns what the player asked for. `input` is the
/// frame's pointer input (the UI has its own copy; the deck needs the wheel and the presses).
pub fn frame(
    ui: &mut Ui,
    input: &UiInput,
    state: &mut SidebarState,
    model: &SidebarModel,
    setup: &Setup<'_>,
) -> Vec<Action> {
    frame_with_pictures(ui, input, state, model, setup, None)
}

/// [`frame`], with the build pictures of WP11.17h: an item whose role has a picture in `pictures`
/// shows it (tinted by the player's colour in its team area) instead of the coloured tile and the
/// short name. Without `pictures` (or for a role without one) the coloured tile stays. The HUD is
/// laid out here for the whole window in the default frame; the game's HUD does it once for all
/// its blocks and calls [`frame_in`].
pub fn frame_with_pictures(
    ui: &mut Ui,
    input: &UiInput,
    state: &mut SidebarState,
    model: &SidebarModel,
    setup: &Setup<'_>,
    pictures: Option<Pictures<'_>>,
) -> Vec<Action> {
    let hud = crate::hud_layout::layout(
        ui.screen(),
        ui.scale(),
        crate::hud_layout::shipped_look(),
        setup.edge_band_px,
        crate::hud_layout::FrameMode::default(),
        setup.minimap,
    );
    let looks = Looks {
        look: setup.look,
        money: setup.money,
    };
    frame_in(ui, input, state, model, looks, pictures, &hud)
}

/// [`frame_with_pictures`] in the HUD layout `hud`, which the HUD's other blocks share: drawing and
/// hit test read the same rectangles.
pub fn frame_in(
    ui: &mut Ui,
    input: &UiInput,
    state: &mut SidebarState,
    model: &SidebarModel,
    Looks { look, money }: Looks<'_>,
    pictures: Option<Pictures<'_>>,
    hud: &HudLayout,
) -> Vec<Action> {
    let lay = sidebar_layout::layout_in(hud);
    let cursor = input.cursor;
    let over = |r: Rect| cursor.is_some_and(|(x, y)| r.contains(x, y));

    // The wheel over the deck scrolls the items.
    if input.wheel != 0.0 && over(lay.deck) {
        state.scroll = sidebar_layout::scrolled(
            state.scroll,
            input.wheel,
            model.items.len(),
            lay.columns,
            lay.rows_visible,
        );
    }
    state.scroll = sidebar_layout::clamp_scroll(
        state.scroll,
        model.items.len(),
        lay.columns,
        lay.rows_visible,
    );

    let pen = Pen {
        lay: &lay,
        metrics: &hud.metrics,
        look,
        cursor,
    };
    // Two blocking blocks: the credits mounted on the deck, drawn first, and the deck.
    if let Some(credits) = model.credits {
        let short = money_view::is_short(money, credits, model.waiting_for_credits);
        crate::hud_mounts::credits(ui, hud, credits, short);
    }
    ui.block_rect(lay.deck);
    let fitting = &material().fittings.deck;
    let block = &material().block;
    framed_block(ui, lay.deck, block, Cut::Diagonal, fitting, hud.compact);
    draw_tools(ui, &pen, model);
    draw_tabs(ui, &pen, model, state.tab);
    draw_items(ui, &pen, model, state.scroll, pictures);
    draw_scroll_mark(ui, &pen, state.scroll, model.items.len());
    if let Some(hint) = &model.empty_hint {
        draw_empty_hint(ui, &pen, hint);
    }
    if let Some((x, y)) = cursor
        && let Some(Hit::Item(i)) = lay.hit(x, y, state.scroll, model.items.len())
    {
        let words = model.waiting_words[i].as_deref();
        // The tooltip stands over the deck, so of the tile only its column matters.
        let tile = lay.slot(i % lay.columns);
        let mark = ui.mark();
        draw_tooltip(ui, &lay, tile, &model.items[i], words, look);
        hud_motion::tooltip(ui, mark, lay.scale);
    }

    // The clicks. A press on a tab shows it; a press on an item is its action.
    let mut actions = Vec::new();
    if let Some((x, y)) = cursor {
        for (button, index) in [(Button::Left, 0), (Button::Right, 2)] {
            if !input.pressed[index] {
                continue;
            }
            match lay.hit(x, y, state.scroll, model.items.len()) {
                Some(Hit::Tab(tab)) if button == Button::Left => {
                    state.tab = tab;
                    state.scroll = 0;
                }
                Some(Hit::Item(i)) => {
                    if button == Button::Left && !model.items[i].affordable {
                        ui.kick(crate::hud_mounts::REFUSED);
                    }
                    actions.extend(model.items[i].click(button));
                }
                // The Repair and Sell plates (WP6.6): left switches the mode, right leaves it.
                // Dim and silent while the world has no repair and sale rules.
                Some(Hit::Tool(mode)) if model.tools.is_some() => actions.push(match button {
                    Button::Left => Action::ToggleMode(mode),
                    Button::Right => Action::LeaveMode,
                }),
                // The repeat plate (WP6.10): a left click flips the repeat of the factory of the
                // open tab; dim and silent while that tab has no factory.
                Some(Hit::Repeat) if button == Button::Left => {
                    actions.extend(model.repeat.map(|r| Action::Send(r.click())));
                }
                _ => {}
            }
        }
    }
    actions
}

/// The look and the ink of a rail button: dead without its rules, pressed in with a brass foot while its
/// mode is on, lighter under the pointer, else at rest.
pub(crate) fn button_look(live: bool, on: bool, hovered: bool) -> (&'static BoxLook, Color) {
    let m = material();
    if !live {
        (&m.button_dead, m.ink.off)
    } else if on {
        (&m.button_on, m.ink.brass)
    } else if hovered {
        (&m.button_hover, m.ink.bone)
    } else {
        (&m.button, m.ink.bone)
    }
}

/// A button of [`button_look`] on `rect`, the light of the pointer on its way ([`hud_motion::lit`]). Returns its ink.
pub(crate) fn button_plate(
    ui: &mut Ui,
    key: sf_ui::motion::Key,
    rect: Rect,
    (live, on): (bool, bool),
    over: bool,
) -> Color {
    let (look, ink) = button_look(live, on, over);
    if live && !on {
        let m = material();
        hud_motion::lit(ui, key, rect, (&m.button, &m.button_hover), over);
    } else {
        ui.painted(rect, look, Cut::None);
    }
    ink
}

/// The brass foot along the lower edge of `rect`: this one is on.
pub(crate) fn draw_foot(ui: &mut Ui, rect: Rect, scale: f32) {
    let m = material();
    let h = (f32::from(m.foot_px) * scale).round().max(1.0);
    let at = Rect::new(rect.x, rect.bottom() - h, rect.w, h);
    ui.painted(at, &m.foot, Cut::None);
}

/// The rail: Repair, Sell (WP6.6) and Loop (WP6.10). Repair and Sell are dead in a world without their
/// rules, Loop on a tab without a factory.
fn draw_tools(ui: &mut Ui, pen: &Pen, model: &SidebarModel) {
    let lay = pen.lay;
    let labels = [&pen.look.tool_labels.0, &pen.look.tool_labels.1];
    let signs = [Sign::Spanner, Sign::Tag];
    let mode = |m: ToolMode| {
        let on = model.tools.is_some_and(|t| t.mode == Some(m));
        (
            lay.tools[m.index()],
            signs[m.index()],
            labels[m.index()],
            model.tools.is_some(),
            on,
        )
    };
    let [repair, sell] = ToolMode::ALL.map(mode);
    let on = model.repeat.is_some_and(|r| r.on);
    let live = model.repeat.is_some();
    let repeat = (lay.repeat, Sign::Loop, &pen.look.words.repeat, live, on);
    let deck = &pen.metrics.deck;
    let (px, side) = (pen.px(deck.rail_px), pen.px(deck.rail_sign_px).round());
    let gap = pen.px(deck.sign_gap_px).round();
    for (i, (rect, sign, label, live, on)) in (0..).zip([repair, sell, repeat]) {
        let mark = ui.mark();
        let ink = button_plate(ui, ("tool", i), rect, (live, on), pen.over(rect));
        // The sign over the word, the two together in the middle of the button.
        let h = measure(ui, label, px).1;
        let top = (rect.y + (rect.h - side - gap - h) * 0.5).round();
        let x = (rect.x + (rect.w - side) * 0.5).round();
        stamp(ui, sign, Rect::new(x, top, side, side), ink);
        let word = Rect::new(rect.x, top + side + gap, rect.w, h);
        write_in(ui, word, label, px, ink);
        if on {
            let line = lay.scale.round().max(1.0);
            draw_foot(ui, rect.inset(line), lay.scale);
        }
        if live {
            hud_motion::press(ui, ("tool press", i), rect, mark, lay.scale);
        }
    }
}

/// The signs of the tabs: those a control group has for the same things.
const TAB_SIGNS: (Sign, Sign, Sign, Sign) =
    (Sign::Structure, Sign::Soldier, Sign::Vehicle, Sign::Vessel);

/// The four tabs: plates in a row; the shown one is brass with a bright foot, a tab with nothing to build
/// that is not shown is flat.
fn draw_tabs(ui: &mut Ui, pen: &Pen, model: &SidebarModel, shown: Tab) {
    let (m, lay) = (material(), pen.lay);
    let deck = &pen.metrics.deck;
    let (px, side) = (pen.px(deck.tab_px), pen.px(deck.tab_sign_px).round());
    let gap = pen.px(deck.sign_gap_px).round();
    let line = lay.scale.round().max(1.0);
    for (i, tab) in Tab::ALL.into_iter().enumerate() {
        let rect = lay.tabs[i];
        let ink = if tab == shown {
            ui.painted(rect, &m.tab_on, Cut::None);
            m.ink.bone
        } else {
            let (rest, ink) = match model.counts[i] {
                0 => (&m.tab_off, m.ink.off),
                _ => (&m.tab, m.ink.dim),
            };
            let looks = (rest, &m.tab_hover);
            let t = hud_motion::lit(ui, ("tab", i as u64), rect, looks, pen.over(rect));
            hud_motion::blend(ink, m.ink.bone, t)
        };
        // The sign of what the tab builds and its word, the two together in the middle.
        let label = tab.pick(&pen.look.tab_labels);
        let size = measure(ui, label, px);
        let x = (rect.x + (rect.w - side - gap - size.0) * 0.5).round();
        let y = (rect.y + (rect.h - side) * 0.5).round();
        stamp(ui, *tab.pick(&TAB_SIGNS), Rect::new(x, y, side, side), ink);
        write(ui, middle(rect, x + side + gap, size), label, px, ink);
    }
    // The foot of the one that is shown, on its way there from the last one.
    let to = shown.index() as f64;
    let now = ui.glide(("tab foot", 0), to, to, hud_motion::shipped().tab) as f32;
    let (from, on) = (
        lay.tabs[now.floor() as usize],
        lay.tabs[now.ceil() as usize],
    );
    let part = now - now.floor();
    let at = |a: f32, b: f32| (a + (b - a) * part).round();
    let rect = Rect::new(at(from.x, on.x), on.y, at(from.w, on.w), on.h);
    draw_foot(ui, rect.inset(line), lay.scale);
}

/// The items, one tile whole after the other: the picture is one quad of the same draw call.
fn draw_items(
    ui: &mut Ui,
    pen: &Pen,
    model: &SidebarModel,
    scroll: usize,
    pictures: Option<Pictures<'_>>,
) {
    for n in 0..pen.lay.visible_slots() {
        let index = scroll * pen.lay.columns + n;
        let Some(item) = model.items.get(index) else {
            break;
        };
        let words = model.waiting_words[index].as_deref();
        let chosen = model.chosen == Some(item.kind);
        draw_tile(ui, pen, pen.lay.slot(n), item, words, chosen, pictures);
    }
}

/// The scroll mark of a tab with more rows than the deck shows: a bar right of the grid whose thumb
/// stands where the shown rows are in the list ([`Layout::scroll_mark`]).
fn draw_scroll_mark(ui: &mut Ui, pen: &Pen, scroll: usize, items: usize) {
    let width = pen.px(pen.look.scroll_px);
    if let Some((track, thumb)) = pen.lay.scroll_mark(scroll, items, width) {
        ui.painted(track, &material().tile_bar_bed, Cut::None);
        ui.painted(thumb, &material().scroll_thumb, Cut::None);
    }
}

/// The hint of an empty tab in the middle of the item area; cut short with "..." when it is wider than
/// the grid.
fn draw_empty_hint(ui: &mut Ui, pen: &Pen, text: &str) {
    let px = pen.px(pen.metrics.deck.tab_px);
    let text = ui.shorten_in(crate::hud_material::FACE, text, px, pen.lay.area.w);
    write_in(ui, pen.lay.area, &text, px, material().ink.dim);
}

/// The sign of an item that does not go at full speed, for a tile without room for the words: a
/// shape, so the state is not told by a colour alone.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum StateSign {
    /// It stands still (a blocked exit, a stopped factory).
    Waits,
    /// It stands still for want of credits: the struck coins.
    Broke,
    /// It stands still because a structure it needs is gone: a padlock.
    Locked,
    /// It goes slower than at full speed (low power).
    Slow,
}

impl StateSign {
    /// The sign of `item`; `None` while it goes at full speed or is not being built.
    pub(crate) fn of(item: &Item) -> Option<StateSign> {
        match item.waiting {
            Some(Waiting::Credits) => Some(StateSign::Broke),
            Some(Waiting::Needs(_)) => Some(StateSign::Locked),
            Some(Waiting::Exit | Waiting::Stopped) => Some(StateSign::Waits),
            None => item.low_power.then_some(StateSign::Slow),
        }
    }

    /// The rectangles the sign is made of in the square `at`: two upright strokes, or a wedge pointing
    /// down in four steps, or the body and the bow of a padlock. The struck coins are a sign of the atlas.
    pub(crate) fn parts(self, at: Rect) -> Vec<Rect> {
        let sq = at;
        match self {
            StateSign::Broke => Vec::new(),
            StateSign::Locked => {
                let of = |x0: f32, y0: f32, x1: f32, y1: f32| {
                    let at = |v: f32, from: f32, size: f32| (from + v * size / 12.0).round();
                    let (l, t) = (at(x0, sq.x, sq.w), at(y0, sq.y, sq.h));
                    Rect::new(l, t, at(x1, sq.x, sq.w) - l, at(y1, sq.y, sq.h) - t)
                };
                vec![
                    of(1.0, 5.0, 11.0, 12.0),
                    of(3.0, 0.0, 9.0, 2.0),
                    of(3.0, 2.0, 5.0, 5.0),
                    of(7.0, 2.0, 9.0, 5.0),
                ]
            }
            StateSign::Waits => {
                let w = (at.w * 0.34).round().max(1.0);
                vec![
                    Rect::new(at.x, at.y, w, at.h),
                    Rect::new(at.right() - w, at.y, w, at.h),
                ]
            }
            StateSign::Slow => {
                let edge = |v: f32| (v * at.w / 8.0).round();
                let row = |v: f32| at.y + (v * at.h / 4.0).round();
                (0..4)
                    .map(|i| {
                        let i = i as f32;
                        let (x0, x1) = (at.x + edge(i), at.right() - edge(i));
                        Rect::new(x0, row(i), (x1 - x0).max(1.0), row(i + 1.0) - row(i))
                    })
                    .collect()
            }
        }
    }
}

/// The side of the square a [`StateSign`] stands in, pixels.
fn sign_side(look: &SidebarLook, scale: f32) -> f32 {
    (f32::from(look.state_sign_px) * scale).round().max(4.0)
}

/// What the count chip of a tile says, with the loop sign (WP6.10) as a word before the
/// figure when the factory repeats. `None` = nothing to say.
fn chip_text(item: &Item, look: &SidebarLook) -> Option<(String, String)> {
    let sign = match item.repeating {
        true => look.words.repeating.clone(),
        false => String::new(),
    };
    let count = match item.count {
        0 => String::new(),
        n => n.to_string(),
    };
    (item.repeating || item.count > 0).then_some((sign, count))
}

/// The count in the upper left corner of the tile. Returns its place.
fn draw_chip(ui: &mut Ui, pen: &Pen, tile: Rect, item: &Item) -> Option<Rect> {
    let (sign, count) = chip_text(item, pen.look)?;
    let (m, deck) = (material(), &pen.metrics.deck);
    let pad = pen.px(pen.look.chip_pad_px).round();
    let (sign_px, count_px) = (pen.px(deck.why_px), pen.px(deck.count_px));
    let (sw, sh) = measure(ui, &sign, sign_px);
    let (cw, ch) = measure(ui, &count, count_px);
    let between = if sign.is_empty() || count.is_empty() {
        0.0
    } else {
        pad
    };
    let w = (sw + between + cw + 2.0 * pad).round();
    let h = sh.max(ch).round();
    let edge = pen.px(3).round();
    let chip = Rect::new(tile.x + edge, tile.y + edge, w, h);
    ui.painted(chip, &m.chip, Cut::None);
    let at = middle(chip, chip.x + pad, (sw, sh));
    write_flat(ui, at, &sign, sign_px, m.ink.brass);
    let at = middle(chip, chip.right() - pad - cw, (cw, ch));
    write_flat(ui, at, &count, count_px, m.ink.figure);
    Some(chip)
}

/// The price in the upper right corner of the tile, on a dark ground; with struck coins before it when it
/// is more than the credits (left out only where `most` pixels do not even hold them close together).
fn draw_price(ui: &mut Ui, pen: &Pen, inner: Rect, item: &Item, most: f32) {
    let (m, deck) = (material(), &pen.metrics.deck);
    let px = pen.px(deck.price_px);
    let price = item.cost.to_string();
    let (w, h) = measure(ui, &price, px);
    let side = (px * 0.85).round();
    // Beside a wide count on a small tile the coins stand closer to the figures: they are the sign that does
    // not need the colour.
    let roomy = item.affordable || w + side + pen.px(13).round() <= most;
    let (pad, gap) = match roomy {
        true => (pen.px(5).round(), pen.px(3).round()),
        false => (pen.px(2).round(), pen.px(1).round()),
    };
    let struck = !item.affordable && w + 2.0 * pad + side + gap <= most;
    let wide = (w + 2.0 * pad + if struck { side + gap } else { 0.0 }).round();
    let ground = Rect::new(inner.right() - wide, inner.y, wide, h.round());
    ui.painted(ground, &m.tile_price, Cut::None);
    let ink = if item.affordable {
        m.ink.brass
    } else {
        m.ink.rust
    };
    if struck {
        let y = (ground.y + (ground.h - side) * 0.5).round();
        let at = Rect::new(ground.x + pad, y, side, side);
        ui.sign(sf_ui::Sign::NoCoins, at, ink);
    }
    let at = middle(ground, ground.right() - pad - w, (w, h));
    write_flat(ui, at, &price, px, ink);
}

/// Over the strip of a tile that is being built, at its right end: how far along it is, or the sign and the
/// words of why it waits. Words that do not fit leave the sign alone; the tooltip has them.
fn draw_state(ui: &mut Ui, pen: &Pen, tile: Rect, item: &Item, words: Option<&str>) {
    let (m, deck) = (material(), &pen.metrics.deck);
    let sign = StateSign::of(item);
    let (text, px, ink) = match (item.waiting.is_some(), words, item.progress) {
        (true, Some(words), _) => (sentence(words), pen.px(deck.why_px), m.ink.rust),
        (false, _, Some(permille)) => {
            let ink = if sign.is_some() {
                m.ink.amber
            } else {
                m.ink.figure
            };
            (format!("{}%", permille / 10), pen.px(deck.percent_px), ink)
        }
        _ => return,
    };
    let (w, h) = measure(ui, &text, px);
    let side = sign.map_or(0.0, |_| sign_side(pen.look, pen.lay.scale));
    let gap = if sign.is_some() {
        (side * 0.4).round()
    } else {
        0.0
    };
    let pad = pen.px(pen.look.chip_pad_px).round();
    let edge = pen.px(3).round();
    let fits = side + gap + w + 2.0 * (pad + edge) <= tile.w;
    let whole = if fits { side + gap + w } else { side };
    let whole = (whole + 2.0 * pad).round();
    let bar = bar_rect(pen.lay, tile);
    let chip = Rect::new(
        tile.right() - edge - whole,
        (bar.y - edge - h).round(),
        whole,
        h.round(),
    );
    ui.painted(chip, &m.chip, Cut::None);
    let x = chip.x + pad;
    if let Some(sign) = sign {
        let y = (chip.y + (chip.h - side) * 0.5).round();
        let at = Rect::new(x, y, side, side);
        if sign == StateSign::Broke {
            ui.sign(sf_ui::Sign::NoCoins, at, ink);
        }
        for part in sign.parts(at) {
            ui.fill(part, ink);
        }
    }
    if fits {
        write_flat(ui, middle(chip, x + side + gap, (w, h)), &text, px, ink);
    }
}

/// Over the strip of the chosen structure, at its left end: the next click on the field places it.
fn draw_place(ui: &mut Ui, pen: &Pen, tile: Rect) {
    let m = material();
    let (word, px) = (&pen.look.words.place, pen.px(pen.metrics.deck.why_px));
    let (w, h) = measure(ui, word, px);
    let (pad, edge) = (pen.px(pen.look.chip_pad_px).round(), pen.px(3).round());
    let y = bar_rect(pen.lay, tile).y - edge - h;
    let chip = Rect::new(tile.x + edge, y.round(), (w + 2.0 * pad).round(), h.round());
    ui.painted(chip, &m.tile_place, Cut::None);
    write_flat(
        ui,
        middle(chip, chip.x + pad, (w, h)),
        word,
        px,
        m.ink.brass,
    );
}

/// One tile: its picture (or the colour and the short name of a role without one), the strip with the
/// name, the price, the count, and what it is doing.
fn draw_tile(
    ui: &mut Ui,
    pen: &Pen,
    tile: Rect,
    item: &Item,
    words: Option<&str>,
    chosen: bool,
    pictures: Option<Pictures<'_>>,
) {
    let (m, lay, deck) = (material(), pen.lay, &pen.metrics.deck);
    let (motion, key) = (hud_motion::shipped(), u64::from(item.kind.0));
    let mark = ui.mark();
    // The figures say what is; the hand and the bar are on their way there.
    let progress = item
        .progress
        .map(|v| hud_motion::progress(ui, ("progress", key), v));
    let line = lay.scale.round().max(1.0);
    let inner = tile.inset(line);
    ui.painted(tile, &m.tile, Cut::None);
    let strip = strip_rect(lay, tile);
    match pictures.and_then(|p| p.layer(item.kind).map(|l| (l, p.tint))) {
        Some((layer, tint)) => sidebar_pictures::draw(ui, inner, layer, tint, &m.tile_framing),
        None => {
            let c = item.picture.color;
            ui.fill(inner, Color(c.0, c.1, c.2, 255));
            // The label stands between the price and the strip; it gives way to the figures of an item that is
            // being built.
            let price = measure(ui, "0", pen.px(deck.price_px)).1.round();
            let free = Rect::new(inner.x, inner.y + price, inner.w, inner.h - strip.h - price);
            let px = pen.px(pen.look.label_px);
            let (w, h) = measure(ui, &item.picture.label, px);
            let busy = item.progress.is_some() || chip_text(item, pen.look).is_some();
            if !busy && w <= free.w && h <= free.h {
                write_in(ui, free, &item.picture.label, px, m.ink.bone);
            }
        }
    }
    if item.progress.is_some() || item.waiting.is_some() || item.count > 0 {
        // One that waits its turn is veiled whole.
        let held = item.waiting.is_some();
        m.tile_sweep.draw(ui, inner, progress.unwrap_or(0), held);
    } else if !item.affordable {
        ui.painted(inner, &m.tile_unpaid, Cut::None);
    }
    ui.painted(tile, &m.tile_edge, Cut::None);
    // Under the texts: the light of the pointer never greys them, nor does the one of an item that is done.
    let to = f64::from(u8::from(item.progress >= Some(motion.done.from)));
    let glide = sf_ui::Glide {
        up_ms: 0,
        down_ms: motion.done.ms,
        curve: sf_ui::Curve::Out,
    };
    let done = ui.glide(("done", key), to, to, glide) as f32;
    if to == 0.0 && done > 0.0 {
        let light = motion.done.light;
        ui.fill(inner, light.with_alpha((f32::from(light.3) * done) as u8));
    }
    let place = chosen && item.progress.is_none() && item.waiting.is_none();
    let over = hud_motion::hover(ui, ("tile", key), pen.over(tile) && !chosen);
    if chosen {
        // One that waits for its place on the field says so with a slow wave.
        let low = f32::from(motion.pulse.low_pct) / 100.0;
        let light = match place {
            true => low + (1.0 - low) * ui.wave(motion.pulse.ms),
            false => 1.0,
        };
        let alpha = (light * 255.0).round() as u8;
        ui.painted_ex(tile, &m.tile_chosen, Cut::None, 0.0, alpha);
    } else {
        ui.painted_ex(
            tile,
            &m.tile_hover,
            Cut::None,
            0.0,
            (over * 255.0).round() as u8,
        );
    }
    // Over the light of the chosen one, inside its line, so that the name keeps its contrast.
    let marked = if chosen { line } else { 0.0 };
    let strip_in = Rect::new(
        strip.x + marked,
        strip.y,
        strip.w - 2.0 * marked,
        strip.h - marked,
    );
    ui.painted(strip_in, &m.tile_strip, Cut::None);

    // The name has the whole strip; one that is still too long has its short form (`sidebar.ron`).
    let bar = bar_rect(lay, tile);
    let inset = pen.px(deck.text_inset_px).round();
    let px = pen.px(deck.name_px);
    let room = tile.w - 2.0 * inset;
    let whole = sentence(&item.name);
    let name = match measure(ui, &whole, px).0 <= room {
        true => whole,
        false => tile_name(&item.name, pen.look),
    };
    let name = ui.shorten_in(crate::hud_material::FACE, &name, px, room);
    let size = measure(ui, &name, px);
    write(
        ui,
        middle(strip, tile.x + inset, size),
        &name,
        px,
        m.ink.bone,
    );
    let chip = draw_chip(ui, pen, tile, item);
    let taken = chip.map_or(0.0, |c| c.right() - inner.x + pen.px(3));
    draw_price(ui, pen, inner, item, inner.w - taken);
    draw_state(ui, pen, tile, item, words);
    if place {
        draw_place(ui, pen, tile);
    }
    if let Some(permille) = progress {
        ui.painted(bar, &m.tile_bar_bed, Cut::None);
        // A bar that stands still is broken into dashes, whatever its colour.
        let dash = pen.px(pen.look.bar_dash_px);
        let (fill, parts) = match StateSign::of(item) {
            Some(StateSign::Slow) => (&m.bar_mid, 1),
            Some(_) => (&m.bar_low, (bar.w / dash).round() as u32),
            None => (&m.bar_good, 1),
        };
        fill_bar(ui, bar, permille, fill, parts);
    }
    hud_motion::press(ui, ("tile press", key), tile, mark, lay.scale);
}

/// The lines of the tooltip of `item`: its name, what it costs, how long it takes and, in the
/// warning colour, why it waits. Words are `sidebar.ron`.
pub(crate) fn tooltip_lines(
    item: &Item,
    words: Option<&str>,
    look: &SidebarLook,
) -> Vec<(String, bool)> {
    let tps = sf_math::TICKS_PER_SECOND;
    let secs = (item.ticks + tps / 2) / tps;
    let mut lines = vec![
        (sentence(&item.name), false),
        (
            format!("{} {}", look.words.cost, item.cost),
            !item.affordable,
        ),
        (
            format!("{} {} {}", look.words.time, secs, look.words.seconds),
            false,
        ),
    ];
    if let Some(w) = words {
        lines.push((sentence(w), true));
    }
    lines
}

/// The place of the tooltip of `lines` for the item in `tile`: centred on the tile, kept between the
/// deck's left and right edges, `tip_gap_px` over the deck, so it never covers the deck, the map or a
/// selection beside it. It is `tip_width_px` wide, or as wide as its longest line.
pub(crate) fn tooltip_rect(
    ui: &Ui,
    lay: &Layout,
    tile: Rect,
    look: &SidebarLook,
    lines: &[(String, bool)],
) -> Rect {
    let px = |v: u16| f32::from(v) * lay.scale;
    let pad = px(look.tip_pad_px).round();
    let (mut w, mut h) = (px(look.tip_width_px) - 2.0 * pad, 0.0_f32);
    for (i, (text, _)) in lines.iter().enumerate() {
        let (lw, lh) = measure(ui, text, tip_px(look, lay, i));
        w = w.max(lw);
        h += lh.ceil();
    }
    let (w, h) = ((w + 2.0 * pad).round(), h + 2.0 * pad);
    Rect::new(
        (tile.x + (tile.w - w) * 0.5)
            .min(lay.deck.right() - w)
            .max(lay.deck.x)
            .round(),
        (lay.deck.y - px(look.tip_gap_px) - h).round(),
        w,
        h,
    )
}

/// The size of line `i` of the tooltip: the name, then the others.
fn tip_px(look: &SidebarLook, lay: &Layout, i: usize) -> f32 {
    let v = if i == 0 {
        look.tip_title_px
    } else {
        look.tip_text_px
    };
    f32::from(v) * lay.scale
}

/// The tooltip over the deck while the pointer is on a tile. It does not take the pointer: the tile under
/// it stays the one it is on.
fn draw_tooltip(
    ui: &mut Ui,
    lay: &Layout,
    tile: Rect,
    item: &Item,
    words: Option<&str>,
    look: &SidebarLook,
) {
    let m = material();
    let lines = tooltip_lines(item, words, look);
    let rect = tooltip_rect(ui, lay, tile, look, &lines);
    ui.painted(rect, &m.tooltip, Cut::None);
    let pad = (f32::from(look.tip_pad_px) * lay.scale).round();
    let mut y = rect.y + pad;
    for (i, (text, warn)) in lines.iter().enumerate() {
        let px = tip_px(look, lay, i);
        let ink = if *warn {
            m.ink.rust
        } else if i == 0 {
            m.ink.bone
        } else {
            m.ink.dim
        };
        write(ui, (rect.x + pad, y), text, px, ink);
        y += measure(ui, text, px).1.ceil();
    }
}

#[cfg(test)]
pub(crate) mod tests;
