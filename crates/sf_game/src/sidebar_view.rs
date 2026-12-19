//! Drawing the sidebar and reading its clicks (WP11.1, `docs/rules/sidebar.md`). The model
//! ([`SidebarModel`]) says what to show, the layout ([`crate::sidebar_layout`]) where; this builds
//! the quads on the UI and turns a press on a tab or an item into a state change or an
//! [`Action`]. Every size, word and colour is `assets/config/sidebar.ron`
//! ([`sf_data::sidebar_look`]).
//!
//! The whole column is one blocking panel: a click anywhere on it is the UI's, so it never
//! reaches the map (no selection box, no order behind it). A press acts when the button goes
//! down, as the genre does.

use sf_data::money_look::MoneyLook;
use sf_data::sidebar_look::{Rgba, SidebarLook};
use sf_ui::{ButtonState, Color, PlateLabel, Rect, Ui, UiInput};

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

/// The picture of the item whose slot is `tile`: the tile less its inset all round, the strip (price and
/// state) and the progress bar at the bottom.
pub(crate) fn picture_rect(ui: &Ui, look: &SidebarLook, tile: Rect) -> Rect {
    let scale = ui.scale();
    let small = f32::from(look.small_px) * scale;
    let bar_h = (f32::from(look.bar_height_px) * scale).round().max(1.0);
    let strip_h = (small * f32::from(look.strip_pct) / 100.0).round();
    let inset = (f32::from(look.picture_inset_px) * scale).round();
    Rect::new(
        tile.x + inset,
        tile.y + inset,
        tile.w - 2.0 * inset,
        (tile.h - strip_h - bar_h - inset).max(0.0),
    )
}

/// The box of the count badge (the number of this item going up or waiting), top right of `picture`.
fn count_badge_rect(ui: &Ui, look: &SidebarLook, picture: Rect, count: u8) -> Rect {
    let scale = ui.scale();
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
fn loop_sign_rect(ui: &Ui, look: &SidebarLook, picture: Rect) -> Rect {
    let scale = ui.scale();
    let pad = (f32::from(look.text_pad_px) * scale).round();
    let (w, h) = ui.measure_px(&look.words.repeating, f32::from(look.repeating_px) * scale);
    Rect::new(picture.x, picture.y, w + 2.0 * pad, h.ceil())
}

/// The box of the label of a picture, centred in the picture; under the loop sign when the item
/// `repeating` wears one, so the two boxes never meet.
fn label_rect(ui: &Ui, look: &SidebarLook, picture: Rect, label: &str, repeating: bool) -> Rect {
    let mut area = picture;
    if repeating {
        let sign = loop_sign_rect(ui, look, picture);
        area.y += sign.h;
        area.h = (area.h - sign.h).max(0.0);
    }
    let (w, h) = ui.measure_px(label, f32::from(look.label_px) * ui.scale());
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
fn centered(ui: &mut Ui, rect: Rect, text: &str, px: f32, c: Color) {
    let (w, h) = ui.measure_px(text, px);
    ui.text_px_at(
        (rect.x + (rect.w - w) * 0.5).round(),
        (rect.y + (rect.h - h) * 0.5).round(),
        text,
        px,
        c,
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

/// What the sidebar is drawn with besides the model.
#[derive(Copy, Clone, Debug)]
pub struct Setup<'a> {
    /// `sidebar.ron`.
    pub look: &'a SidebarLook,
    /// `money_look.ron`: the word and the colours of the credits.
    pub money: &'a MoneyLook,
    /// The width of the edge-scroll band (`input.ron`), in physical pixels.
    pub edge_band_px: f32,
    /// The minimap sits under the column.
    pub minimap: bool,
}

/// Builds the sidebar on `ui` for this frame and returns what the player asked for. `input` is the
/// frame's pointer input (the UI has its own copy; the sidebar needs the wheel and the presses).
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
/// short name. Without `pictures` (or for a role without one) the coloured tile stays.
pub fn frame_with_pictures(
    ui: &mut Ui,
    input: &UiInput,
    state: &mut SidebarState,
    model: &SidebarModel,
    setup: &Setup<'_>,
    pictures: Option<Pictures<'_>>,
) -> Vec<Action> {
    let Setup {
        look,
        money,
        edge_band_px,
        minimap,
    } = *setup;
    let scale = ui.scale();
    let lay = sidebar_layout::layout(ui.screen(), scale, look, edge_band_px, minimap);
    let cursor = input.cursor;
    let over = |r: Rect| cursor.is_some_and(|(x, y)| r.contains(x, y));

    // The wheel over the column scrolls the items.
    if input.wheel != 0.0 && over(lay.column) {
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

    ui.panel_rect(lay.column);
    draw_money(ui, &lay, model, look, money);
    draw_power(ui, &lay, model, look);
    draw_tools(ui, &lay, model, look, cursor);
    draw_tabs(ui, &lay, model, state.tab, look, cursor);
    draw_items(ui, &lay, model, state.scroll, look, cursor, pictures);
    if let Some(hint) = &model.empty_hint {
        draw_empty_hint(ui, &lay, hint, look);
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
                // The Repair and Sell buttons (WP6.6): left switches the mode, right leaves it.
                // Dim and silent while the world has no repair and sale rules.
                Some(Hit::Tool(mode)) if model.tools.is_some() => actions.push(match button {
                    Button::Left => Action::ToggleMode(mode),
                    Button::Right => Action::LeaveMode,
                }),
                // The repeat button (WP6.10): a left click flips the repeat of the factory of the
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

fn draw_money(
    ui: &mut Ui,
    lay: &Layout,
    model: &SidebarModel,
    look: &SidebarLook,
    money: &MoneyLook,
) {
    ui.fill(lay.money, color(look.colors.power_back));
    let Some(credits) = model.credits else { return };
    let px = f32::from(look.text_px) * ui.scale() * f32::from(look.credits_text_pct) / 100.0;
    let text = money_view::readout_text(money, credits);
    let c = money_view::readout_color(money, credits, model.waiting_for_credits);
    let (_, h) = ui.measure_px(&text, px);
    ui.text_px_at(
        lay.money.x + (f32::from(look.credits_inset_px) * ui.scale()).round(),
        (lay.money.y + (lay.money.h - h) * 0.5).round(),
        &text,
        px,
        c,
    );
}

fn draw_power(ui: &mut Ui, lay: &Layout, model: &SidebarModel, look: &SidebarLook) {
    let c = &look.colors;
    let scale = ui.scale();
    let px = f32::from(look.small_px) * scale;
    ui.fill(lay.power, color(c.power_back));
    match model.power {
        None => {
            // No power rules (WP6.4 is not built): a neutral frame that says so.
            ring(ui, lay.power, scale.round(), color(c.power_neutral));
            let text = format!("{}: {}", look.words.power, look.words.power_none);
            centered(ui, lay.power, &text, px, color(c.text_dim));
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
            let text = format!("{}: {}/{}", look.words.power, reading.used, reading.made);
            centered(ui, lay.power, &text, px, color(c.text));
        }
    }
}

/// The state of a mode button: dead without its rules (or without a factory, for Loop), lit while
/// its mode is on, hovered, else at rest.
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

/// The Repair and Sell buttons under the power bar (WP6.6) and the repeat button (WP6.10): steel
/// plates of the theme (fix round of WP11.17a); the one whose mode is on is lit (pressed plate and
/// corner brackets), a dead one is hatched.
fn draw_tools(
    ui: &mut Ui,
    lay: &Layout,
    model: &SidebarModel,
    look: &SidebarLook,
    cursor: Option<(f32, f32)>,
) {
    let how = PlateLabel {
        px: Some(f32::from(look.text_px) * ui.scale()),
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
    let state = tool_state(live, on, live && over(rect));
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
    let px = f32::from(look.text_px) * ui.scale();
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

/// The items in three passes: the tiles (with the coloured tile of an item without a picture), then
/// the pictures, then what lies over them (badges, signs, the strip, the bar, the ring, the hover).
/// WP11.17h split them so the pictures cost two batches rather than two per item; since WP11.17g a
/// picture costs no batch at all (the mode is per vertex), and the passes only keep the painter's
/// order. WP11.17i rewrites this drawing.
fn draw_items(
    ui: &mut Ui,
    lay: &Layout,
    model: &SidebarModel,
    scroll: usize,
    look: &SidebarLook,
    cursor: Option<(f32, f32)>,
    pictures: Option<Pictures<'_>>,
) {
    let shown = |n: usize| {
        let index = scroll * lay.columns + n;
        model
            .items
            .get(index)
            .map(|item| (index, item, lay.slot(n)))
    };
    let sprite = |item: &Item| pictures.and_then(|p| p.set.sprite(item.kind));
    for n in 0..lay.visible_slots() {
        let Some((_, item, rect)) = shown(n) else {
            break;
        };
        draw_tile_under(ui, rect, item, sprite(item).is_some(), look);
    }
    if let Some(p) = pictures {
        for n in 0..lay.visible_slots() {
            let Some((_, item, rect)) = shown(n) else {
                break;
            };
            if let Some(s) = sprite(item) {
                let well = picture_rect(ui, look, rect);
                sidebar_pictures::draw(ui, well, s, p.set.size(), p.tint);
            }
        }
    }
    for n in 0..lay.visible_slots() {
        let Some((index, item, rect)) = shown(n) else {
            break;
        };
        let words = model.waiting_words[index].as_deref();
        draw_tile(
            ui,
            rect,
            item,
            words,
            sprite(item).is_some(),
            model.chosen == Some(item.kind),
            look,
            cursor,
        );
    }
}

/// Draws the hint of an empty tab in the item area. It gives way (fix round of WP11.17a) when the
/// item area is lower than the text (a large UI scale in a low window cuts the column short), and
/// is cut short with "..." when it is wider than the column.
fn draw_empty_hint(ui: &mut Ui, lay: &Layout, text: &str, look: &SidebarLook) {
    let px = f32::from(look.small_px) * ui.scale();
    let rect = Rect::new(
        lay.area.x,
        lay.area.y,
        lay.area.w,
        lay.tile.1.min(lay.area.h),
    );
    let text = ui.shorten(text, px, rect.w);
    if ui.measure_px(&text, px).1 <= rect.h {
        centered(ui, rect, &text, px, color(look.colors.text_dim));
    }
}

/// The tile's back and, for an item without a build picture (WP11.17h), the coloured tile with the
/// short name. An item with a picture leaves its well to the picture pass: no colour, no label.
fn draw_tile_under(ui: &mut Ui, rect: Rect, item: &Item, pictured: bool, look: &SidebarLook) {
    let c = &look.colors;
    ui.fill(rect, color(c.tile_back));
    if pictured {
        return;
    }
    // The picture: a coloured tile with the short name.
    let picture = picture_rect(ui, look, rect);
    ui.fill(picture, tile_color(item.picture.color));
    let label = label_rect(ui, look, picture, &item.picture.label, item.repeating);
    // The label gives way when it does not fit inside the picture (under the loop sign at a small
    // UI scale, where the 12 px floor makes it taller than the room): the count badge, the price
    // and the picture still tell the item (fix round of WP11.17a, `docs/rules/ui_theme.md`).
    if label_fits(picture, label) {
        ui.text_px_at(
            label.x,
            label.y,
            &item.picture.label,
            f32::from(look.label_px) * ui.scale(),
            color(c.text),
        );
    }
}

/// What lies over a tile's picture: the count badge, the loop sign, the strip, the bar, the ring
/// and the hover. `pictured`: the well shows a build picture (WP11.17h), which carries no text, so
/// the strip names the item while it is idle.
#[allow(clippy::too_many_arguments)]
fn draw_tile(
    ui: &mut Ui,
    rect: Rect,
    item: &Item,
    words: Option<&str>,
    pictured: bool,
    chosen: bool,
    look: &SidebarLook,
    cursor: Option<(f32, f32)>,
) {
    let c = &look.colors;
    let scale = ui.scale();
    let small = f32::from(look.small_px) * scale;
    let bar_h = (f32::from(look.bar_height_px) * scale).round().max(1.0);
    let strip_h = (small * f32::from(look.strip_pct) / 100.0).round();
    let inset = (f32::from(look.picture_inset_px) * scale).round();
    let pad = (f32::from(look.text_pad_px) * scale).round();
    let picture = picture_rect(ui, look, rect);
    // The count of this item that is going up or waits in a queue, top right.
    if item.count > 0 {
        let text = item.count.to_string();
        let badge = count_badge_rect(ui, look, picture, item.count);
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
        let badge = loop_sign_rect(ui, look, picture);
        ui.fill(badge, color(c.tool_active));
        ui.text_px_at(
            badge.x + pad,
            badge.y,
            text,
            f32::from(look.repeating_px) * scale,
            color(c.tile_back),
        );
    }
    // The strip under the picture: the price left, why it waits right.
    let strip_y = picture.bottom() + inset;
    let (_, th) = ui.measure_px("0", small);
    let ty = (strip_y + (strip_h - th) * 0.5).round();
    let price_color = if item.affordable { c.text_dim } else { c.warn };
    ui.text_px_at(
        rect.x + pad,
        ty,
        &item.cost.to_string(),
        small,
        color(price_color),
    );
    // On the right: why it waits, else how far along it is in percent.
    let right_text = match (words, item.progress) {
        (Some(words), _) => Some((words.to_owned(), c.warn)),
        (None, Some(permille)) => Some((format!("{}%", permille / 10), c.text)),
        (None, None) => None,
    };
    // The words give way to the price when the two do not fit side by side (a narrow tile at a
    // small UI scale): the bar's colour still tells that the item waits.
    let price_right = rect.x + pad + ui.measure_px(&item.cost.to_string(), small).0;
    if let Some((text, text_color)) = right_text {
        let (w, _) = ui.measure_px(&text, small);
        let x = (rect.right() - w - pad).round();
        if x >= price_right {
            ui.text_px_at(x, ty, &text, small, color(text_color));
        }
    } else if pictured {
        // An idle item with a picture: its short name on the right of the strip, on the tile's back
        // (the text colour on `tile_back`, 4.5:1 or more, where a label over a bright picture was
        // 1.4:1); cut short with "..." when the room right of the price is narrower (fix round of
        // WP11.17h, `docs/rules/sidebar.md`).
        let room = rect.right() - pad - (price_right + pad);
        let label = ui.shorten(&item.picture.label, small, room.max(0.0));
        if !label.is_empty() {
            let (w, _) = ui.measure_px(&label, small);
            let x = (rect.right() - w - pad).round();
            ui.text_px_at(x, ty, &label, small, color(c.text));
        }
    }
    // The progress bar along the bottom edge.
    if let Some(permille) = item.progress {
        let bar = Rect::new(rect.x, rect.bottom() - bar_h, rect.w, bar_h);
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

#[cfg(test)]
mod tests;
