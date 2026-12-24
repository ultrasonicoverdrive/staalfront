//! What is mounted on the blocks of the HUD and hangs from its upper edge (WP11.17m-2,
//! `docs/rules/hud.md`): the control groups on the map block, the credits as lamp figures on the deck, the
//! power gauge beside the map, the plate with the time and the player's units, and the text plates of the
//! alert, the mission text and the notices. Where they stand is [`crate::hud_layout`], their sizes
//! `hud.ron`, what they are made of `hud_material.ron`.

use sf_data::hud_look::{Cluster, Groups};
use sf_data::units::Category;
use sf_sim::{EntityView, PlayerId, UnitClass};
use sf_ui::{BoxLook, Color, Cut, Fitting, Rect, Sign, Ui, UiInput};

use crate::hud_layout::{HudLayout, MinimapBlock};
use crate::hud_material::{framed_block, measure, middle, shipped as material, write};
use crate::selection::{Selection, facts};
use crate::selection_view::category_of;
use crate::sidebar::{PowerReading, power_fill};
use crate::sidebar_view::StateSign;
use crate::sim_snapshot::SimSnapshot;

/// How far a mounted plate reaches behind its block, and the top plate beyond the window's edge, logical
/// pixels: its lower (upper) edge is never seen. An engine constant.
const BEHIND: f32 = 12.0;
/// The most rows of one text plate; a longer text ends in "...".
pub const MOST_ROWS: usize = 3;

/// One control group as its cell shows it.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupCell {
    /// How many of its members live; 0 = an empty cell.
    pub count: u32,
    /// The sign of what most of them are.
    pub sign: Option<Sign>,
}

/// The cells of all control groups, the first is key 1.
pub type GroupCells = [GroupCell; Groups::CELLS as usize];

/// The sign of a sort of thing.
fn sign_of(category: Category) -> Option<Sign> {
    match category {
        Category::Infantry => Some(Sign::Soldier),
        Category::Vehicle => Some(Sign::Vehicle),
        Category::Vessel => Some(Sign::Vessel),
        Category::Structure => Some(Sign::Structure),
        Category::Object => None,
    }
}

/// The control groups of `selection` as their cells show them: the living members, and the sign of the
/// largest sort among them (of two as large, the first member's).
pub fn group_cells(selection: &Selection, world: &SimSnapshot) -> GroupCells {
    std::array::from_fn(|n| {
        let members = selection.group(n).iter();
        let sorts: Vec<Option<Category>> = members
            .filter_map(|&id| facts(world, id))
            .map(|f| category_of(f.kind))
            .collect();
        let of = |c: &Option<Category>| sorts.iter().filter(|s| *s == c).count();
        // `max_by_key` takes the last of equals, so it is asked from the back.
        let most = sorts.iter().rev().max_by_key(|c| of(c)).copied().flatten();
        GroupCell {
            count: sorts.len() as u32,
            sign: most.and_then(sign_of),
        }
    })
}

/// How many units `player` has: everything of theirs that moves by itself.
pub fn unit_count(world: &SimSnapshot, player: PlayerId) -> u32 {
    let own = world.views().iter().filter(|v| v.owner == player);
    let moves = |v: &&EntityView| {
        world
            .stats_for(v)
            .is_some_and(|s| s.class() == UnitClass::Mobile)
    };
    own.filter(moves).count() as u32
}

/// The square of `side` pixels in the middle of the height of `at`, `x` from the window's left edge.
fn square(at: Rect, x: f32, side: f32) -> Rect {
    let y = (at.y + (at.h - side) * 0.5).round();
    Rect::new(x.round(), y, side, side)
}

/// The control groups on top of the map block, to be drawn before it. Returns the group whose cell the left
/// button went down on, empty or not.
pub fn groups(
    ui: &mut Ui,
    input: &UiInput,
    hud: &HudLayout,
    at: &MinimapBlock,
    cells: &GroupCells,
) -> Option<usize> {
    let (m, look, scale) = (material(), &hud.metrics.groups, hud.scale);
    ui.block_rect(at.groups);
    let behind = (BEHIND * scale).round();
    let plate = Rect::new(at.groups.x, at.groups.y, at.groups.w, at.groups.h + behind);
    let none = Fitting::default();
    framed_block(ui, plate, &m.mount, Cut::Top, &none, hud.compact);
    let px = f32::from(look.text_px) * scale;
    let mut pressed = None;
    for (n, (rect, cell)) in at.cells.iter().zip(cells).enumerate() {
        let over = input.cursor.is_some_and(|(x, y)| rect.contains(x, y));
        let (plate, ink) = match (cell.count > 0, over) {
            (true, true) => (&m.group_hover, m.ink.bone),
            (true, false) => (&m.group_cell, m.ink.bone),
            (false, _) => (&m.group_empty, m.ink.off),
        };
        ui.painted(*rect, plate, Cut::None);
        let number = (n + 1).to_string();
        let size = measure(ui, &number, px);
        let sign = cell.sign.filter(|_| cell.count > 0);
        let side = match look.sign_px {
            0 => look.mark_px,
            v => v,
        };
        let side = (f32::from(side) * scale).round();
        let gap = scale.round().max(1.0);
        let wide = size.0 + sign.map_or(0.0, |_| gap + side);
        let x = rect.x + (rect.w - wide) * 0.5;
        write(ui, middle(*rect, x, size), &number, px, ink);
        if let Some(sign) = sign {
            let to = square(*rect, x + size.0 + gap, side);
            match look.sign_px {
                0 => ui.fill(to, m.ink.brass),
                _ => ui.sign(sign, to, ink),
            }
        }
        if over && input.pressed[0] {
            pressed = Some(n);
        }
    }
    pressed
}

/// The credits on top of the deck, to be drawn before it: lamp figures in a dark display, with coins before
/// them; `short` = few, or a build waits for them: another colour, and the coins are struck out.
pub fn credits(ui: &mut Ui, hud: &HudLayout, credits: u64, short: bool) {
    let (m, look, scale) = (material(), &hud.metrics.credits, hud.scale);
    let at = hud.credits;
    ui.block_rect(at);
    let behind = (BEHIND * scale).round();
    let plate = Rect::new(at.x, at.y, at.w, at.h + behind);
    let none = Fitting::default();
    framed_block(ui, plate, &m.mount, Cut::Top, &none, hud.compact);
    let px = |v: u16| (f32::from(v) * scale).round();
    let (side, top) = (px(look.pad_px.0), px(look.pad_px.1));
    let foot = (2.0 * scale).round();
    let display = Rect::new(
        at.x + side,
        at.y + top,
        at.w - 2.0 * side,
        at.h - top - foot,
    );
    ui.painted(display, &m.display, Cut::None);
    let (on, sign) = match short {
        true => (m.ink.credits_short, Sign::NoCoins),
        false => (m.ink.credits, Sign::Coins),
    };
    let inset = px(look.inset_px);
    let coins = square(display, display.x + inset, px(look.sign_px));
    ui.sign(sign, coins, on);
    // More figures than places: they come closer to the coins, and past that they are smaller.
    let places = usize::from(look.places);
    let room = display.right() - coins.right() - 2.0 * inset;
    let figures = credits.to_string().len().max(places);
    let mut h = px(look.figure_px);
    while h > 8.0 && Ui::lamp_width(figures, h) > room {
        h -= 1.0;
    }
    let y = (display.y + (display.h - Ui::lamp_height(h)) * 0.5).round();
    let colours = [on, m.ink.lamp_off, on.with_alpha(m.ink.lamp_glow)];
    ui.lamp_figures(credits, places, (display.right() - inset, y), h, colours);
}

/// A figure of the gauge: thousands as "12k" where the whole of it has no room.
fn short_figure(ui: &Ui, v: u32, px: f32, room: f32) -> String {
    let whole = v.to_string();
    match measure(ui, &whole, px).0 > room {
        true => format!("{}k", v / 1000),
        false => whole,
    }
}

/// The column of the gauge at `at`, whole segments high, and the height of one: under the bolt and above
/// the two rows of figures.
pub fn gauge_column(ui: &Ui, hud: &HudLayout, at: Rect) -> (Rect, f32) {
    let (look, scale) = (&hud.metrics.minimap, hud.scale);
    let px = |v: f32| (v * scale).round();
    let row = measure(ui, "0", f32::from(look.text_px) * scale).1.round();
    let top = at.y + px(5.0) + px(f32::from(look.bolt_px)) + px(3.0);
    let foot = at.bottom() - 2.0 * row - px(5.0);
    let n = f32::from(look.segments.max(1));
    let pitch = ((foot - top) / n).floor().max(2.0);
    let side = px(f32::from(look.side_px));
    // What whole segments leave over stands above and under them.
    let top = top + ((foot - top - pitch * n) * 0.5).round().max(0.0);
    let column = Rect::new(at.x + side, top, at.w - 2.0 * side, pitch * n);
    (column, pitch)
}

/// The power gauge beside the map: a bolt, a column in segments as full as the power is used, and the used
/// over the made at its foot. Used over made, the column is amber and the bolt gives its place to the sign
/// of a slow tile. Without power rules it is dark, with a dash.
pub fn gauge(ui: &mut Ui, hud: &HudLayout, at: Rect, power: Option<PowerReading>) {
    let (m, look, scale) = (material(), &hud.metrics.minimap, hud.scale);
    ui.painted(at, &m.display, Cut::None);
    let px = |v: f32| (v * scale).round();
    let text_px = f32::from(look.text_px) * scale;
    let bolt = px(f32::from(look.bolt_px));
    let head = Rect::new(
        at.x + ((at.w - bolt) * 0.5).round(),
        at.y + px(5.0),
        bolt,
        bolt,
    );
    let (permille, low) = power.map_or((0, false), power_fill);
    match low {
        true => {
            let side = (bolt * 0.72).round();
            let to = square(head, at.x + (at.w - side) * 0.5, side);
            for part in StateSign::Slow.parts(to) {
                ui.fill(part, m.ink.amber);
            }
        }
        false => ui.sign(Sign::Bolt, head, m.ink.gauge),
    }

    let ink = if low { m.ink.amber } else { m.ink.gauge };
    let room = at.w - px(2.0);
    let (used, made) = match power {
        Some(p) => (
            short_figure(ui, p.used, text_px, room),
            short_figure(ui, p.made, text_px, room),
        ),
        None => {
            let none = &crate::sidebar_view::shipped_look().words.power_none;
            (none.clone(), String::new())
        }
    };
    let row = measure(ui, "0", text_px).1.round();
    let line = scale.round().max(1.0);
    let rule = Rect::new(
        at.x + px(6.0),
        at.bottom() - row - px(2.0),
        at.w - 2.0 * px(6.0),
        line,
    );
    for (text, y) in [(&used, rule.y - row), (&made, rule.y + line)] {
        let (w, _) = measure(ui, text, text_px);
        let to = ((at.x + (at.w - w) * 0.5).round(), y.round());
        write(ui, to, text, text_px, ink);
    }
    ui.fill(rule, ink.with_alpha(130));

    let n = f32::from(look.segments.max(1));
    let (column, pitch) = gauge_column(ui, hud, at);
    // An upright bar: its segments are counted from its foot, so the lit part lies on the dark one's.
    let part = |segments: f32| {
        let h = segments * pitch;
        Rect::new(column.x, column.bottom() - h, column.w, h)
    };
    ui.painted_ex(part(n), &m.gauge_off, Cut::None, -pitch, 255);
    let lit = (n * f32::from(permille) / 1000.0).round();
    let lit = if permille > 0 { lit.max(1.0) } else { 0.0 };
    let fill = if low { &m.gauge_low } else { &m.gauge_on };
    ui.painted_ex(part(lit), fill, Cut::None, -pitch, 255);
}

/// The plate in the middle of the upper edge: the time of the match and the player's units (`None` where
/// nobody plays). `edge_band` keeps the part at the window's edge open for the edge scroll.
pub fn centre(ui: &mut Ui, hud: &HudLayout, clock: &str, units: Option<u32>, edge_band: f32) {
    let (m, look, scale) = (material(), &hud.metrics.centre, hud.scale);
    ui.block_rect(hud.centre_hit(edge_band));
    let at = hud.centre;
    let beyond = (BEHIND * scale).round();
    let plate = Rect::new(at.x, at.y - beyond, at.w, at.h + beyond);
    let fitting = &m.fittings.centre;
    framed_block(ui, plate, &m.centre, Cut::Bottom, fitting, hud.compact);
    let px = |v: u16| (f32::from(v) * scale).round();
    let text_px = f32::from(look.text_px) * scale;
    let (sign, gap, sep) = (px(look.sign_px), px(look.gap_px), px(look.sep_px));
    let line = scale.round().max(1.0);
    // The rim at the foot is part of the plate, not of the room.
    let row = Rect::new(at.x, at.y, at.w, at.h - px(6));
    let units = units.map(|n| n.to_string());
    let clock_w = measure(ui, clock, text_px).0;
    let units_w = units.as_ref().map_or(0.0, |u| {
        2.0 * sep + line + sign + gap + measure(ui, u, text_px).0
    });
    let x = (row.x + (row.w - sign - gap - clock_w - units_w) * 0.5).round();
    let say = |ui: &mut Ui, x: f32, what: Sign, text: &str| {
        ui.sign(what, square(row, x, sign), m.ink.dim);
        let size = measure(ui, text, text_px);
        let to = middle(row, x + sign + gap, size);
        write(ui, to, text, text_px, m.ink.bone);
        x + sign + gap + size.0
    };
    let x = say(ui, x, Sign::Clock, clock);
    if let Some(units) = &units {
        let tall = (row.h * 0.55).round();
        let y = (row.y + (row.h - tall) * 0.5).round();
        let rule = Rect::new((x + sep).round(), y, line, tall);
        ui.fill(rule, m.ink.off.with_alpha(150));
        say(ui, x + 2.0 * sep + line, Sign::People, units);
    }
}

/// What a text plate is painted as, its sign with the sign's ink, and the ink of the text.
#[derive(Copy, Clone)]
pub struct PlateLook {
    pub paint: &'static BoxLook,
    pub sign: Option<(Sign, Color)>,
    pub ink: Color,
}

/// The sizes of a text plate in physical pixels.
#[derive(Copy, Clone, Debug)]
pub struct PlateSizes {
    pub text_px: f32,
    /// The height of a plate of one row, and what each further row adds.
    pub row: f32,
    pub step: f32,
    /// Beside the text and between two plates.
    pub pad: f32,
    pub gap: f32,
    pub sign: f32,
}

impl PlateSizes {
    pub fn of(look: &Cluster, scale: f32) -> PlateSizes {
        let px = |v: u16| (f32::from(v) * scale).round();
        let text_px = f32::from(look.text_px) * scale;
        PlateSizes {
            text_px,
            row: px(look.line_px),
            step: (text_px * 1.25).round(),
            pad: px(look.pad_px),
            gap: px(look.gap_px),
            sign: (text_px * 0.85).round(),
        }
    }

    /// The height of a plate of `rows` rows.
    pub fn height(&self, rows: usize) -> f32 {
        self.row + rows.saturating_sub(1) as f32 * self.step
    }

    /// What a plate is wider than its text, with or without a sign.
    pub fn beside(&self, sign: bool) -> f32 {
        let sign = if sign {
            self.sign + (self.pad * 0.7).round()
        } else {
            0.0
        };
        2.0 * self.pad + sign
    }
}

/// A plate with `rows` of text at `at`, as wide as its longest row; its sign stands in the first row. Does
/// not take the pointer. Returns its place.
pub fn text_plate(
    ui: &mut Ui,
    at: (f32, f32),
    rows: &[String],
    look: PlateLook,
    s: &PlateSizes,
) -> Rect {
    let text_w = rows
        .iter()
        .map(|t| measure(ui, t, s.text_px).0)
        .fold(0.0, f32::max)
        .ceil();
    let wide = text_w + s.beside(look.sign.is_some());
    let plate = Rect::new(at.0, at.1, wide, s.height(rows.len()));
    ui.painted(plate, look.paint, Cut::None);
    let first = Rect::new(plate.x, plate.y, plate.w, s.row);
    if let Some((sign, ink)) = look.sign {
        ui.sign(sign, square(first, plate.x + s.pad, s.sign), ink);
    }
    let x = plate.right() - s.pad - text_w;
    for (i, row) in rows.iter().enumerate() {
        let line = Rect::new(plate.x, first.y + i as f32 * s.step, plate.w, s.row);
        let size = measure(ui, row, s.text_px);
        write(ui, middle(line, x, size), row, s.text_px, look.ink);
    }
    plate
}

/// The plate of a mission's message.
pub fn quiet_plate() -> PlateLook {
    let m = material();
    PlateLook {
        paint: &m.text_plate,
        sign: Some((Sign::Star, m.ink.brass)),
        ink: m.ink.bone,
    }
}

/// The plate of an alert.
pub fn alert_plate() -> PlateLook {
    let m = material();
    PlateLook {
        paint: &m.alert_plate,
        sign: Some((Sign::Warning, m.ink.alert)),
        ink: m.ink.alert,
    }
}

/// The plate of a notice.
pub fn notice_plate(sign: Option<Sign>) -> PlateLook {
    let m = material();
    PlateLook {
        paint: &m.notice,
        sign: sign.map(|s| (s, m.ink.brass)),
        ink: m.ink.bone,
    }
}
