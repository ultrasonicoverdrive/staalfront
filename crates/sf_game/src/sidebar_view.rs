//! Drawing the build deck and its resources plate, and reading their clicks (WP11.1, rebuilt for the
//! deck in WP11.17i, `docs/rules/hud.md`). The model ([`SidebarModel`]) says what to show, the layout
//! ([`crate::sidebar_layout`], on [`crate::hud_layout`]) where; this builds the quads on the UI and
//! turns a press on a tab, a rail plate or an item into a state change or an [`Action`]. The words,
//! colours and text sizes are `assets/config/sidebar.ron` ([`sf_data::sidebar_look`]), the sizes of
//! the parts `assets/config/hud.ron`.
//!
//! The deck and the resources plate are blocking panels: a click anywhere on them is the UI's, so
//! it never reaches the map (no selection box, no order behind it). A press acts when the button
//! goes down, as the genre does.

use sf_data::money_look::MoneyLook;
use sf_data::sidebar_look::{Rgba, SidebarLook};
use sf_ui::{ButtonState, Color, Face, MaterialKind, PlateLabel, Rect, Ui, UiInput};

use crate::hud_layout::HudLayout;
use crate::money_view;
use crate::repair_mode::ToolMode;
use crate::sidebar::{Action, Button, Item, SidebarModel, Tab, power_fill};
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

fn color(c: Rgba) -> Color {
    Color(c.0, c.1, c.2, c.3)
}

/// The colour of a picture tile.
fn tile_color(c: (u8, u8, u8)) -> Color {
    Color(c.0, c.1, c.2, 255)
}

/// The picture well of the item whose slot is `tile`: the top of the tile, as wide as the tile. The
/// picture is drawn 1:1 into it (filtered to this very size, `sidebar_pictures`); the strip with the
/// price and the state lies under it and the progress bar under that, so the bar never covers the
/// picture, and with it never the role glyph baked into a picture's bottom left corner.
pub(crate) fn picture_rect(lay: &Layout, tile: Rect) -> Rect {
    Rect::new(tile.x, tile.y, tile.w, lay.parts.well_h.min(tile.h))
}

/// The strip under the well: the price left, the percent or the reason it waits right.
pub(crate) fn strip_rect(lay: &Layout, tile: Rect) -> Rect {
    let top = tile.y + lay.parts.well_h.min(tile.h);
    Rect::new(
        tile.x,
        top,
        tile.w,
        (tile.bottom() - lay.parts.bar_h - top).max(0.0),
    )
}

/// The progress bar of a tile: the lowest rows of its strip.
pub(crate) fn bar_rect(lay: &Layout, tile: Rect) -> Rect {
    let h = lay.parts.bar_h.min(tile.h);
    Rect::new(tile.x, tile.bottom() - h, tile.w, h)
}

/// The box of the count badge (the number of this item going up or waiting), top right of `picture`.
fn count_badge_rect(ui: &Ui, look: &SidebarLook, scale: f32, picture: Rect, count: u8) -> Rect {
    let pad = (f32::from(look.text_pad_px) * scale).round();
    let (w, h) = ui.measure_px(&count.to_string(), f32::from(look.small_px) * scale);
    Rect::new(
        picture.right() - w - 2.0 * pad,
        picture.y,
        w + 2.0 * pad,
        h + pad,
    )
}

/// The box of the loop sign at the top left of `picture` (WP6.10): the word `words.repeating` at
/// `repeating_px`, a padding left and right, no padding above or below; the height is whole pixels, rounded up, so the label
/// that is centred below it (also on whole pixels) never meets it.
fn loop_sign_rect(ui: &Ui, look: &SidebarLook, scale: f32, picture: Rect) -> Rect {
    let pad = (f32::from(look.text_pad_px) * scale).round();
    let (w, h) = ui.measure_face(
        Face::Display,
        &look.words.repeating,
        f32::from(look.repeating_px) * scale,
        0.0,
    );
    Rect::new(picture.x, picture.y, w + 2.0 * pad, h.ceil())
}

/// The box of the label of a picture, centred in the picture; under the loop sign when the item
/// `repeating` wears one, so the two boxes never meet.
fn label_rect(
    ui: &Ui,
    look: &SidebarLook,
    scale: f32,
    picture: Rect,
    label: &str,
    repeating: bool,
) -> Rect {
    let mut area = picture;
    if repeating {
        let sign = loop_sign_rect(ui, look, scale, picture);
        area.y += sign.h;
        area.h = (area.h - sign.h).max(0.0);
    }
    let (w, h) = ui.measure_px(label, f32::from(look.label_px) * scale);
    // Never above the area: at a very small UI scale the 12 px floor of the theme (WP11.17a) makes
    // the label taller than the room under the sign, and it then hangs down instead of up into it.
    Rect::new(
        (area.x + (area.w - w) * 0.5).round(),
        (area.y + (area.h - h) * 0.5).round().max(area.y.ceil()),
        w,
        h,
    )
}

/// The label box lies wholly inside the picture.
fn label_fits(picture: Rect, label: Rect) -> bool {
    label.x >= picture.x
        && label.right() <= picture.right()
        && label.y >= picture.y
        && label.bottom() <= picture.bottom()
}

/// Text with its box centred in `rect`.
fn centered(ui: &mut Ui, face: Face, rect: Rect, text: &str, px: f32, c: Color) {
    let (w, h) = ui.measure_face(face, text, px, 0.0);
    ui.text_face_at(
        face,
        (
            (rect.x + (rect.w - w) * 0.5).round(),
            (rect.y + (rect.h - h) * 0.5).round(),
        ),
        text,
        px,
        c,
        0.0,
    );
}

/// A frame of `thickness` px round `rect`.
fn ring(ui: &mut Ui, rect: Rect, thickness: f32, c: Color) {
    let t = thickness.max(1.0);
    ui.fill(Rect::new(rect.x, rect.y, rect.w, t), c);
    ui.fill(Rect::new(rect.x, rect.bottom() - t, rect.w, t), c);
    ui.fill(Rect::new(rect.x, rect.y + t, t, rect.h - 2.0 * t), c);
    ui.fill(
        Rect::new(rect.right() - t, rect.y + t, t, rect.h - 2.0 * t),
        c,
    );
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

    // Two blocking blocks: the resources plate (top right) and the deck (bottom right).
    ui.panel_rect(lay.resources);
    ui.panel_rect(lay.deck);
    draw_money(ui, &lay, model, look, money);
    draw_power(ui, &lay, model, look);
    draw_tools(ui, &lay, model, look, cursor);
    draw_tabs(ui, &lay, model, state.tab, look, cursor);
    draw_items(ui, &lay, model, state.scroll, look, cursor, pictures);
    draw_scroll_mark(ui, &lay, state.scroll, model.items.len(), look);
    if let Some(hint) = &model.empty_hint {
        draw_empty_hint(ui, &lay, hint, look);
    }
    if let Some((x, y)) = cursor
        && let Some(Hit::Item(i)) = lay.hit(x, y, state.scroll, model.items.len())
    {
        let words = model.waiting_words[i].as_deref();
        // The tooltip stands over the deck, so of the tile only its column matters.
        let tile = lay.slot(i % lay.columns);
        draw_tooltip(ui, &lay, tile, &model.items[i], words, look);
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
                Some(Hit::Item(i)) => actions.extend(model.items[i].click(button)),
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

/// The credits, in the resources plate: the figure of the display face, in the warning colour when
/// they are few or a build waits.
fn draw_money(
    ui: &mut Ui,
    lay: &Layout,
    model: &SidebarModel,
    look: &SidebarLook,
    money: &MoneyLook,
) {
    let Some(credits) = model.credits else { return };
    let px = f32::from(look.text_px) * lay.scale * f32::from(look.credits_text_pct) / 100.0;
    let text = money_view::readout_text(money, credits);
    let c = money_view::readout_color(money, credits, model.waiting_for_credits);
    let (_, h) = ui.measure_face(Face::Display, &text, px, 0.0);
    ui.text_face_at(
        Face::Display,
        (
            lay.money.x
                + (f32::from(look.credits_inset_px) * lay.scale)
                    .round()
                    .min(lay.money.w),
            (lay.money.y + (lay.money.h - h) * 0.5).round(),
        ),
        &text,
        px,
        c,
        0.0,
    );
}

/// The power bar, in the resources plate: a recess bed, the fill, and "made / used" over it.
fn draw_power(ui: &mut Ui, lay: &Layout, model: &SidebarModel, look: &SidebarLook) {
    let c = &look.colors;
    let px = f32::from(look.small_px) * lay.scale;
    ui.fill(lay.power, color(c.power_back));
    match model.power {
        None => {
            // A world without power rules: an empty bar with a dash for the numbers.
            ring(
                ui,
                lay.power,
                lay.scale.round().max(1.0),
                color(c.power_neutral),
            );
            let text = format!("{}: {}", look.words.power, look.words.power_none);
            let text = ui.shorten_in(Face::Display, &text, px, lay.power.w);
            centered(ui, Face::Display, lay.power, &text, px, color(c.text_dim));
        }
        Some(reading) => {
            let (permille, low) = power_fill(reading);
            let fill = Rect::new(
                lay.power.x,
                lay.power.y,
                (lay.power.w * f32::from(permille) / 1000.0).round(),
                lay.power.h,
            );
            ui.fill(fill, color(if low { c.power_low } else { c.power_fill }));
            // Low power has the sign of the tiles too, left of the numbers, so the colour does not
            // stand alone.
            let mut room = lay.power;
            if low {
                let pad = (f32::from(look.text_pad_px) * lay.scale).round();
                let side = sign_side(look, lay.scale);
                let y = (room.y + (room.h - side) * 0.5).round();
                for part in StateSign::Slow.parts(Rect::new(room.x + pad, y, side, side)) {
                    ui.fill(part, color(c.text));
                }
                room = Rect::new(room.x + pad + side, room.y, room.w - pad - side, room.h);
            }
            let text = format!("{}: {}/{}", look.words.power, reading.used, reading.made);
            let text = ui.shorten_in(Face::Display, &text, px, room.w);
            centered(ui, Face::Display, room, &text, px, color(c.text));
        }
    }
}

/// The state of a mode plate: dead without its rules, lit while its mode is on, hovered, else at
/// rest.
fn tool_state(live: bool, on: bool, hovered: bool) -> ButtonState {
    if !live {
        ButtonState::Disabled
    } else if on {
        ButtonState::Lit
    } else if hovered {
        ButtonState::Hover
    } else {
        ButtonState::Idle
    }
}

/// The rail: Repair, Sell (WP6.6) and Loop (WP6.10) as steel plates of the theme; the one whose mode
/// is on is lit (pressed plate and corner brackets). Repair and Sell are hatched in a world without
/// their rules. Loop on a tab without a factory is a plate at rest with the theme's dim label, as a tab
/// with nothing to build is: it is not switched off, there is only nothing here to repeat.
fn draw_tools(
    ui: &mut Ui,
    lay: &Layout,
    model: &SidebarModel,
    look: &SidebarLook,
    cursor: Option<(f32, f32)>,
) {
    let how = PlateLabel {
        px: Some(f32::from(look.text_px) * lay.scale),
        face: Some(ui.theme().type_.compact_label_face),
        ..PlateLabel::default()
    };
    let over = |r: Rect| cursor.is_some_and(|(x, y)| r.contains(x, y));
    let labels = [&look.tool_labels.0, &look.tool_labels.1];
    for mode in ToolMode::ALL {
        let rect = lay.tools[mode.index()];
        let live = model.tools.is_some();
        let on = model.tools.is_some_and(|t| t.mode == Some(mode));
        let state = tool_state(live, on, live && over(rect));
        ui.button_look_ex(rect, labels[mode.index()], state, how);
    }
    let rect = lay.repeat;
    let live = model.repeat.is_some();
    let on = model.repeat.is_some_and(|r| r.on);
    let state = tool_state(true, on, live && over(rect));
    let how = PlateLabel {
        color: (!live).then(|| ui.theme().text.dim),
        ..how
    };
    ui.button_look_ex(rect, &look.words.repeat, state, how);
}

/// The four tabs: steel plates; the shown one carries the accent underline (also under the
/// cursor), a tab with nothing to build that is not shown has the theme's dim label.
fn draw_tabs(
    ui: &mut Ui,
    lay: &Layout,
    model: &SidebarModel,
    shown: Tab,
    look: &SidebarLook,
    cursor: Option<(f32, f32)>,
) {
    let px = f32::from(look.text_px) * lay.scale;
    let dim = ui.theme().text.dim;
    let face = Some(ui.theme().type_.compact_label_face);
    for (i, tab) in Tab::ALL.into_iter().enumerate() {
        let rect = lay.tabs[i];
        let hovered = cursor.is_some_and(|(x, y)| rect.contains(x, y));
        let is_shown = tab == shown;
        let state = if hovered {
            ButtonState::Hover
        } else if is_shown {
            ButtonState::Selected
        } else {
            ButtonState::Idle
        };
        let how = PlateLabel {
            px: Some(px),
            color: (model.counts[i] == 0 && !is_shown && !hovered).then_some(dim),
            selected: is_shown,
            face,
        };
        ui.button_look_ex(rect, tab.pick(&look.tab_labels), state, how);
    }
}

/// The items: for each tile its back, its picture (or the coloured tile), and what lies over them
/// (badges, signs, the strip, the bar, the ring, the hover). WP11.17g made the passes of WP11.17h
/// pointless (the mode is per vertex), so one tile is drawn whole after the other.
fn draw_items(
    ui: &mut Ui,
    lay: &Layout,
    model: &SidebarModel,
    scroll: usize,
    look: &SidebarLook,
    cursor: Option<(f32, f32)>,
    pictures: Option<Pictures<'_>>,
) {
    for n in 0..lay.visible_slots() {
        let index = scroll * lay.columns + n;
        let Some(item) = model.items.get(index) else {
            break;
        };
        let rect = lay.slot(n);
        let sprite = pictures.and_then(|p| p.set.sprite(item.kind));
        draw_tile_under(ui, lay, rect, item, sprite.is_some(), look);
        if let (Some(p), Some(s)) = (pictures, sprite) {
            sidebar_pictures::draw(ui, picture_rect(lay, rect), s, p.tint);
        }
        let words = model.waiting_words[index].as_deref();
        draw_tile(
            ui,
            lay,
            rect,
            item,
            words,
            model.chosen == Some(item.kind),
            look,
            cursor,
        );
    }
}

/// The scroll mark of a tab with more rows than the deck shows: a bar right of the grid whose thumb
/// stands where the shown rows are in the list ([`Layout::scroll_mark`]).
fn draw_scroll_mark(ui: &mut Ui, lay: &Layout, scroll: usize, items: usize, look: &SidebarLook) {
    let width = f32::from(look.scroll_px) * lay.scale;
    if let Some((track, thumb)) = lay.scroll_mark(scroll, items, width) {
        ui.fill(track, color(look.colors.scroll_back));
        ui.fill(thumb, color(look.colors.scroll_thumb));
    }
}

/// Draws the hint of an empty tab in the item area. It gives way (fix round of WP11.17a) when the
/// item area is lower than the text, and is cut short with "..." when it is wider than the grid.
fn draw_empty_hint(ui: &mut Ui, lay: &Layout, text: &str, look: &SidebarLook) {
    let px = f32::from(look.small_px) * lay.scale;
    let rect = Rect::new(
        lay.area.x,
        lay.area.y,
        lay.area.w,
        lay.tile.1.min(lay.area.h),
    );
    let text = ui.shorten_in(Face::Display, text, px, rect.w);
    if ui.measure_face(Face::Display, &text, px, 0.0).1 <= rect.h {
        centered(
            ui,
            Face::Display,
            rect,
            &text,
            px,
            color(look.colors.text_dim),
        );
    }
}

/// The tile's back and, for an item without a build picture (WP11.17h), the coloured tile with the
/// short name. An item with a picture leaves its well to the picture: no colour, no label.
fn draw_tile_under(
    ui: &mut Ui,
    lay: &Layout,
    rect: Rect,
    item: &Item,
    pictured: bool,
    look: &SidebarLook,
) {
    let c = &look.colors;
    ui.fill(rect, color(c.tile_back));
    if pictured {
        return;
    }
    // The picture: a coloured tile with the short name.
    let picture = picture_rect(lay, rect);
    ui.fill(picture, tile_color(item.picture.color));
    let label = label_rect(
        ui,
        look,
        lay.scale,
        picture,
        &item.picture.label,
        item.repeating,
    );
    // The label gives way when it does not fit inside the picture (under the loop sign at a small
    // UI scale, where the 12 px floor makes it taller than the room): the count badge, the price
    // and the picture still tell the item (fix round of WP11.17a, `docs/rules/ui_theme.md`); so does it
    // when it would meet the count badge (a compact tile, WP11.17i).
    let badge_meets = item.count > 0 && {
        let badge = count_badge_rect(ui, look, lay.scale, picture, item.count);
        badge.x < label.right()
            && label.x < badge.right()
            && badge.y < label.bottom()
            && label.y < badge.bottom()
    };
    if label_fits(picture, label) && !badge_meets {
        ui.text_px_at(
            label.x,
            label.y,
            &item.picture.label,
            f32::from(look.label_px) * lay.scale,
            color(c.text),
        );
    }
}

/// The sign of an item that does not go at full speed, for a tile without room for the words: a
/// shape, so the state is not told by a colour alone.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum StateSign {
    /// It stands still (no credits, a blocked exit, a stopped factory, a missing structure).
    Waits,
    /// It goes slower than at full speed (low power).
    Slow,
}

impl StateSign {
    /// The sign of `item`; `None` while it goes at full speed or is not being built.
    pub(crate) fn of(item: &Item) -> Option<StateSign> {
        if item.waiting.is_some() {
            Some(StateSign::Waits)
        } else {
            item.low_power.then_some(StateSign::Slow)
        }
    }

    /// The rectangles the sign is made of in the square `at`: two upright strokes, or a wedge pointing
    /// down in four steps.
    pub(crate) fn parts(self, at: Rect) -> Vec<Rect> {
        match self {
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

/// The gaps that break the filled part (`fill` pixels) of the bar `bar` into dashes: `dash.0` logical
/// pixels on, `dash.1` off.
fn dash_gaps(bar: Rect, fill: f32, dash: (u16, u16), scale: f32) -> Vec<Rect> {
    let on = (f32::from(dash.0) * scale).round().max(1.0);
    let off = (f32::from(dash.1) * scale).round().max(1.0);
    let n = (fill / (on + off)).ceil().max(0.0) as usize;
    (0..n)
        .map(|i| on + i as f32 * (on + off))
        .filter(|&x| x < fill)
        .map(|x| Rect::new(bar.x + x, bar.y, off.min(fill - x), bar.h))
        .collect()
}

/// What lies over a tile's picture: the count badge, the loop sign, the strip, the bar, the ring
/// and the hover. The tile has no room for the item's name (60 px wide): the name is in the tooltip
/// ([`draw_tooltip`]), the strip says the price and the state.
#[allow(clippy::too_many_arguments)]
fn draw_tile(
    ui: &mut Ui,
    lay: &Layout,
    rect: Rect,
    item: &Item,
    words: Option<&str>,
    chosen: bool,
    look: &SidebarLook,
    cursor: Option<(f32, f32)>,
) {
    let c = &look.colors;
    let scale = lay.scale;
    let small = f32::from(look.small_px) * scale;
    let pad = (f32::from(look.text_pad_px) * scale).round();
    let picture = picture_rect(lay, rect);
    // The count of this item that is going up or waits in a queue, top right.
    if item.count > 0 {
        let text = item.count.to_string();
        let badge = count_badge_rect(ui, look, scale, picture, item.count);
        ui.fill(badge, color(c.badge_back));
        ui.text_px_at(
            badge.x + pad,
            badge.y + (pad * 0.5).round(),
            &text,
            small,
            color(c.text),
        );
    }
    // The loop sign (WP6.10) on an item of a factory that repeats, top left. The label of that item
    // sits below it (`label_rect`), so the sign never covers a letter.
    if item.repeating {
        let text = &look.words.repeating;
        let badge = loop_sign_rect(ui, look, scale, picture);
        ui.fill(badge, color(c.tool_active));
        ui.text_face_at(
            Face::Display,
            (badge.x + pad, badge.y),
            text,
            f32::from(look.repeating_px) * scale,
            color(c.tile_back),
            0.0,
        );
    }
    // The strip under the picture: the price left, why it waits (or how far along it is) right, in
    // the condensed face, so four digits and a percent fit a 52 px tile.
    // The strip has a darker back of its own, so the price reads over any picture and canvas.
    let strip = strip_rect(lay, rect);
    ui.fill(strip, color(c.strip_back));
    let price = item.cost.to_string();
    let price_px = f32::from(look.price_px) * scale;
    let (price_w, th) = ui.measure_face(Face::Display, &price, price_px, 0.0);
    let centred = |h: f32| (strip.y + (strip.h - h) * 0.5).round();
    let ty = centred(th);
    let price_color = if item.affordable { c.text } else { c.warn };
    ui.text_face_at(
        Face::Display,
        (rect.x + pad, ty),
        &price,
        price_px,
        color(price_color),
        0.0,
    );
    // On the right: why it waits, else how far along it is in percent. Words that do not fit beside
    // the price give way to a sign (two strokes: it waits; a wedge pointing down: it goes slower), and
    // the tooltip says why in words.
    let right_text = match (words, item.progress) {
        (Some(words), _) => Some((words.to_owned(), c.warn)),
        (None, Some(permille)) => Some((format!("{}%", permille / 10), c.text)),
        (None, None) => None,
    };
    if let Some((text, text_color)) = right_text {
        let (w, h) = ui.measure_face(Face::Display, &text, small, 0.0);
        let x = (rect.right() - w - pad).round();
        if x >= rect.x + pad + price_w + pad {
            let at = (x, centred(h));
            ui.text_face_at(Face::Display, at, &text, small, color(text_color), 0.0);
        } else if let Some(sign) = StateSign::of(item) {
            let side = sign_side(look, scale);
            let at = Rect::new(rect.right() - pad - side, centred(side), side, side);
            for part in sign.parts(at) {
                ui.fill(part, color(c.warn));
            }
        }
    }
    // The progress bar along the bottom edge, under the picture and its glyph.
    if let Some(permille) = item.progress {
        let bar = bar_rect(lay, rect);
        ui.fill(bar, color(c.bar_back));
        let fill = (bar.w * f32::from(permille.min(1000)) / 1000.0).round();
        let fill_color = if item.waiting.is_some() {
            c.bar_waiting
        } else if item.low_power {
            c.bar_low
        } else {
            c.bar_fill
        };
        ui.fill(Rect::new(bar.x, bar.y, fill, bar.h), color(fill_color));
        if item.waiting.is_some() {
            // A bar that stands still is broken into dashes, whatever its colour.
            for gap in dash_gaps(bar, fill, look.bar_dash_px, scale) {
                ui.fill(gap, color(c.tile_back));
            }
        }
    }
    if chosen {
        ring(
            ui,
            rect,
            (f32::from(look.chosen_ring_px) * scale).round(),
            color(c.tile_chosen),
        );
    }
    if cursor.is_some_and(|(x, y)| rect.contains(x, y)) {
        ui.fill(rect, color(c.tile_hover));
    }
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
        (item.name.clone(), false),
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
        lines.push((w.to_owned(), true));
    }
    lines
}

/// The size and place of the tooltip of `lines` for the item in `tile`: centred on the tile, kept
/// between the deck's left and right edges, its lower edge a tile gap over the deck's top edge, so
/// it never covers the deck, the minimap or a selection slot beside it.
pub(crate) fn tooltip_rect(
    ui: &Ui,
    lay: &Layout,
    tile: Rect,
    look: &SidebarLook,
    lines: &[(String, bool)],
) -> Rect {
    let scale = lay.scale;
    let pad = (f32::from(look.text_pad_px) * scale * 2.0).round();
    let line_h = |i: usize| {
        let px = f32::from(if i == 0 { look.text_px } else { look.small_px }) * scale;
        ui.measure_face(Face::Display, &lines[i].0, px, 0.0)
    };
    let (mut w, mut h) = (0.0_f32, 0.0_f32);
    for i in 0..lines.len() {
        let (lw, lh) = line_h(i);
        w = w.max(lw);
        h += lh;
    }
    let (w, h) = (w + 2.0 * pad, h + 2.0 * pad);
    Rect::new(
        (tile.x + (tile.w - w) * 0.5)
            .min(lay.deck.right() - w)
            .max(lay.deck.x)
            .round(),
        (lay.deck.y - lay.parts.tile_gap * 2.0 - h).round(),
        w,
        h,
    )
}

/// The tooltip over the deck while the cursor is on a tile: a canvas plate (it does not take the
/// pointer, the tile under the cursor stays the one it is on).
fn draw_tooltip(
    ui: &mut Ui,
    lay: &Layout,
    tile: Rect,
    item: &Item,
    words: Option<&str>,
    look: &SidebarLook,
) {
    let lines = tooltip_lines(item, words, look);
    let rect = tooltip_rect(ui, lay, tile, look, &lines);
    ui.plate(rect, MaterialKind::Canvas, Color::WHITE);
    let c = &look.colors;
    let pad = (f32::from(look.text_pad_px) * lay.scale * 2.0).round();
    let mut y = rect.y + pad;
    for (i, (text, warn)) in lines.iter().enumerate() {
        let px = f32::from(if i == 0 { look.text_px } else { look.small_px }) * lay.scale;
        let (_, h) = ui.measure_face(Face::Display, text, px, 0.0);
        let col = if *warn {
            c.warn
        } else if i == 0 {
            c.text
        } else {
            c.text_dim
        };
        ui.text_face_at(Face::Display, (rect.x + pad, y), text, px, color(col), 0.0);
        y += h;
    }
}

#[cfg(test)]
mod tests;
