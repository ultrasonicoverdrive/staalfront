//! What is mounted on the blocks of the HUD and hangs from its upper edge (WP11.17m-2,
//! `docs/rules/hud.md`): the control groups on the map block, the credits on the deck, the
//! power gauge beside the map, the plate with the time and the player's units, and the text plates of the
//! alert, the mission text and the notices. Where they stand is [`crate::hud_layout`], their sizes
//! `hud.ron`, what they are made of `hud_material.ron`.

use sf_data::hud_look::{Cluster, Groups};
use sf_data::units::Category;
use sf_sim::{EntityView, PlayerId, UnitClass};
use sf_ui::{BoxLook, Color, Cut, Rect, Sign, Ui, UiInput};

use crate::hud_layout::{HudLayout, MinimapBlock};
use crate::hud_material::{measure, middle, shipped as material, write, write_flat};
use crate::hud_motion;
use crate::selection::{Selection, facts};
use crate::selection_view::category_of;
use crate::sidebar::{PowerReading, power_fill};
use crate::sidebar_view::StateSign;
use crate::sim_snapshot::SimSnapshot;

/// How far a mounted plate reaches behind its block, and the top plate beyond the window's edge, logical
/// pixels: its lower (upper) edge is never seen. An engine constant.
const BEHIND: f32 = 12.0;
/// What [`Ui::kick`] is told when an item is clicked that costs more than there is.
pub const REFUSED: &str = "refused";
/// The most rows of one text plate; a longer text ends in "...".
pub const MOST_ROWS: usize = 3;

/// One control group as its cell shows it.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupCell {
    /// How many of its members live; 0 = an empty cell.
    pub count: u32,
    /// The sign of what most of them are.
    pub sign: Option<Sign>,
    /// Its living members are what is selected now.
    pub in_use: bool,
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
            in_use: in_use(selection, world, n),
        }
    })
}

/// Whether what is selected is group `n`: all of its members that live and nothing else.
fn in_use(selection: &Selection, world: &SimSnapshot, n: usize) -> bool {
    let chosen = selection.ids();
    let lives = |id: &sf_sim::EntityId| facts(world, *id).is_some();
    let mut members = selection.group(n).iter().filter(|id| lives(id)).peekable();
    let some = members.peek().is_some();
    let all = members.all(|id| chosen.contains(id));
    some && all && chosen.iter().all(|id| selection.group(n).contains(id))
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
    ui.painted(plate, &m.mount, Cut::Top);
    let px = f32::from(look.text_px) * scale;
    let mut pressed = None;
    for (n, (rect, cell)) in at.cells.iter().zip(cells).enumerate() {
        let over = input.cursor.is_some_and(|(x, y)| rect.contains(x, y));
        let (mark, key) = (ui.mark(), n as u64);
        let ink = if cell.in_use {
            ui.painted(*rect, &m.group_on, Cut::None);
            m.ink.gold
        } else if cell.count > 0 {
            let looks = (&m.group_cell, &m.group_hover);
            hud_motion::lit(ui, ("group", key), *rect, looks, over);
            m.ink.bone
        } else {
            ui.painted(*rect, &m.group_empty, Cut::None);
            m.ink.off
        };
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
                0 => ui.fill(to, ink),
                _ => ui.sign(sign, to, ink),
            }
        }
        hud_motion::press(ui, ("group press", key), *rect, mark, scale);
        if over && input.pressed[0] {
            pressed = Some(n);
        }
    }
    pressed
}

/// The credits on top of the deck, to be drawn before it: figures in a dark display, the places before
/// the number as dim zeros, with coins before them; `short` = few, or a build waits for them: another colour, and the coins are struck out. The figures
/// count to a new number; for a moment after a click on an item that costs more ([`REFUSED`]) they are short and
/// shake.
pub fn credits(ui: &mut Ui, hud: &HudLayout, credits: u64, short: bool) {
    let (m, look, scale) = (material(), &hud.metrics.credits, hud.scale);
    let at = hud.credits;
    ui.block_rect(at);
    let behind = (BEHIND * scale).round();
    let plate = Rect::new(at.x, at.y, at.w, at.h + behind);
    ui.painted(plate, &m.mount, Cut::Top);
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
    let motion = hud_motion::shipped();
    let refused = ui.since(REFUSED, motion.refuse.ms);
    let (on, sign) = match short || refused.is_some() {
        true => (m.ink.credits_short, Sign::NoCoins),
        false => (m.ink.credits, Sign::Coins),
    };
    let inset = px(look.inset_px);
    let coins = square(display, display.x + inset, px(look.sign_px));
    let mark = ui.mark();
    ui.sign(sign, coins, on);
    // More figures than places: they come closer to the coins, and past that they are smaller.
    let places = usize::from(look.places);
    let room = display.right() - coins.right() - 2.0 * inset;
    let shown = ui.glide(("credits", 0), credits as f64, credits as f64, motion.count);
    let shown = shown.round() as u64;
    let figures = credits.max(shown).to_string().len().max(places);
    let mut h = px(look.figure_px);
    let widest = "0".repeat(figures);
    while h > 12.0 && measure(ui, &widest, h).0 > room {
        h -= 1.0;
    }
    let shown = shown.to_string();
    let zeros = "0".repeat(places.saturating_sub(shown.len()));
    let size = measure(ui, &shown, h);
    let at = middle(display, display.right() - inset - size.0, size);
    if !zeros.is_empty() {
        let x = (at.0 - measure(ui, &zeros, h).0).round();
        write_flat(ui, (x, at.1), &zeros, h, m.ink.credits_zero);
    }
    write_flat(ui, at, &shown, h, on);
    if let Some(t) = refused {
        // Fewer pixels at every turn, and at rest at the end.
        let turn = (t * f32::from(motion.refuse.turns) * std::f32::consts::TAU).sin();
        let far = f32::from(motion.refuse.px) * scale * (1.0 - t);
        ui.carry(mark, ((turn * far).round(), 0.0), 1.0);
    }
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
/// over the made at its foot. It is green, amber from `power_tight_permille` on, and red with more used than
/// made; then the bolt gives its place to the sign of a slow tile. Without power rules it is dark, with a dash.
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
    let tight = permille >= crate::hud_layout::shipped_look().power_tight_permille;
    let (fill, ink) = match (power, low, tight) {
        (None, ..) => (&m.gauge_on, m.ink.dim),
        (_, true, _) => (&m.gauge_low, m.ink.power_short),
        (_, _, true) => (&m.gauge_tight, m.ink.amber),
        _ => (&m.gauge_on, m.ink.power),
    };
    match low {
        true => {
            let side = (bolt * 0.72).round();
            let to = square(head, at.x + (at.w - side) * 0.5, side);
            for part in StateSign::Slow.parts(to) {
                ui.fill(part, ink);
            }
        }
        false => ui.sign(Sign::Bolt, head, ink),
    }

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
    ui.painted(plate, &m.centre, Cut::Bottom);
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

/// The tooltip of the toggle over the map, over the control groups: it covers nothing of the map. `shown`:
/// the marks show now.
pub fn toggle_tip(ui: &mut Ui, hud: &HudLayout, at: &MinimapBlock, shown: bool) {
    let words = &crate::hud_layout::shipped_look().words;
    let text = match shown {
        true => &words.marks_hide,
        false => &words.marks_show,
    };
    let look = crate::sidebar_view::shipped_look();
    let px = |v: u16| f32::from(v) * hud.scale;
    let (pad, size) = (px(look.tip_pad_px).round(), px(look.tip_text_px));
    let (w, h) = measure(ui, text, size);
    let (w, h) = ((w + 2.0 * pad).ceil(), (h + 2.0 * pad).ceil());
    let y = (at.groups.y - px(look.tip_gap_px) - h).round();
    ui.painted(
        Rect::new(at.block.x, y, w, h),
        &material().tooltip,
        Cut::None,
    );
    write(
        ui,
        (at.block.x + pad, y + pad),
        text,
        size,
        material().ink.bone,
    );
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
        sign: Some((Sign::Star, m.ink.dim)),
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
        sign: sign.map(|s| (s, m.ink.bone)),
        ink: m.ink.bone,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud_layout::{FrameMode, layout, shipped_look};
    use sf_ui::UiConfig;

    const SIZES: [(u32, u32); 4] = [(1280, 720), (1366, 768), (1536, 864), (1920, 1080)];

    /// One frame of `draw` at `size` and UI scale `scale`.
    fn frame(
        size: (u32, u32),
        scale: f32,
        input: UiInput,
        draw: impl FnOnce(&mut Ui, &HudLayout),
    ) -> (Ui, HudLayout) {
        let mut ui = Ui::new(UiConfig {
            scale,
            ..UiConfig::default()
        });
        ui.record_texts();
        ui.begin_frame(input, size, 1.0);
        let window = Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32);
        let mode = FrameMode::default();
        let hud = layout(window, scale, shipped_look(), 4.0, mode, true);
        draw(&mut ui, &hud);
        ui.end_frame();
        (ui, hud)
    }

    fn gauge_of(power: Option<PowerReading>) -> (Ui, HudLayout) {
        frame((1920, 1080), 1.0, UiInput::default(), |ui, hud| {
            gauge(ui, hud, hud.minimap.unwrap().gauge, power);
        })
    }

    fn quads_in(ui: &Ui, c: Color) -> Vec<Rect> {
        let c = [c.0, c.1, c.2, c.3];
        let all = ui.draw_list().vertices.chunks_exact(4);
        all.filter(|q| q.iter().all(|v| v.color == c))
            .map(|q| {
                let (a, b) = (q[0].pos, q[2].pos);
                Rect::new(a[0], a[1], b[0] - a[0], b[1] - a[1])
            })
            .collect()
    }

    fn inside(r: Rect, at: Rect) -> bool {
        r.x >= at.x && r.right() <= at.right() && r.y >= at.y && r.bottom() <= at.bottom()
    }

    /// The gauge: as many whole segments lit from the foot as the share of the power that is used; over what
    /// is made the red column with the wedge, amber from nine parts in ten on; over what is made the wedge, so the colour does not stand alone; dark with a dash without
    /// power rules.
    #[test]
    fn the_gauge_is_as_full_as_the_power_is_used() {
        let m = material();
        let lit =
            |ui: &Ui| [&m.gauge_on, &m.gauge_tight, &m.gauge_low].map(|look| ui.boxes_of(look));
        let wedge = |ui: &Ui, hud: &HudLayout| {
            let head = hud.minimap.unwrap().gauge;
            let parts = quads_in(ui, m.ink.power_short);
            // The steps of the wedge get narrower downwards; a bolt is one quad.
            let steps: Vec<_> = parts
                .iter()
                .filter(|q| q.bottom() < head.y + 30.0)
                .collect();
            steps.len() == 4 && steps.windows(2).all(|p| p[1].w < p[0].w)
        };
        let (ui, hud) = gauge_of(None);
        let (column, pitch) = gauge_column(&ui, &hud, hud.minimap.unwrap().gauge);
        assert_eq!(column.h, pitch * 20.0);
        assert_eq!(ui.boxes_of(&m.gauge_off), [column]);
        assert!(lit(&ui).iter().flatten().all(|r| r.h == 0.0), "dark");
        let dash = crate::sidebar_view::shipped_look();
        assert!(ui.texts().any(|(t, _)| t == dash.words.power_none));
        for (used, segments, tight) in [
            (50, 5.0, false),
            (1, 1.0, false),
            (100, 10.0, false),
            (179, 18.0, false),
            (180, 18.0, true),
            (200, 20.0, true),
        ] {
            let (ui, _) = gauge_of(Some(PowerReading { made: 200, used }));
            let [on, mid, low] = lit(&ui);
            let (one, none) = if tight { (mid, on) } else { (on, mid) };
            let h = segments * pitch;
            let want = Rect::new(column.x, column.bottom() - h, column.w, h);
            assert_eq!(
                (one, none, low),
                (vec![want], vec![], vec![]),
                "{used} of 200"
            );
            assert!(!wedge(&ui, &hud), "{used} of 200");
            let texts: Vec<_> = ui.texts().map(|(t, _)| t.to_owned()).collect();
            assert_eq!(texts, [used.to_string(), "200".to_owned()]);
        }
        let (ui, hud) = gauge_of(Some(PowerReading { made: 20, used: 50 }));
        assert_eq!(lit(&ui), [vec![], vec![], vec![column]]);
        assert!(wedge(&ui, &hud), "the colour does not stand alone");
    }

    /// The figures of the gauge stand in it, under its column, at every size and offered UI scale; five
    /// figures become thousands.
    #[test]
    fn the_figures_of_the_gauge_stand_in_it_at_every_offered_scale() {
        for size in SIZES {
            for &scale in &crate::menu_look::MenuLook::embedded().ui_scales {
                for used in [90, 9_000, 12_000] {
                    let power = Some(PowerReading { made: 10_000, used });
                    let (ui, hud) = frame(size, scale, UiInput::default(), |ui, hud| {
                        gauge(ui, hud, hud.minimap.unwrap().gauge, power);
                    });
                    let at = hud.minimap.unwrap().gauge;
                    let (column, _) = gauge_column(&ui, &hud, at);
                    let texts: Vec<_> = ui.texts().collect();
                    let what = format!("{size:?} x{scale}, {used}: {texts:?} in {at:?}");
                    assert_eq!(texts.len(), 2, "{what}");
                    for (t, b) in &texts {
                        // The tenth under a line of text holds no ink.
                        let ink = Rect::new(b.x, b.y, b.w, b.h * 0.9);
                        assert!(inside(ink, at) && b.y >= column.bottom(), "{what}");
                        let v = t
                            .strip_suffix('k')
                            .map(|t| t.parse::<u32>().unwrap() * 1000);
                        let v = v.unwrap_or_else(|| t.parse().unwrap());
                        assert!(v == used || v == 10_000, "{what}");
                    }
                    assert!(texts[0].1.bottom() <= texts[1].1.y + 2.0, "{what}");
                }
            }
        }
    }

    /// The credits stand in the display on the deck: the places before the number are dim zeros, a
    /// number longer than the places still stands in the display, and short of money the colour and the
    /// sign change together.
    #[test]
    fn the_credits_stand_in_their_display_at_every_offered_scale() {
        let m = material();
        for size in SIZES {
            for &scale in &crate::menu_look::MenuLook::embedded().ui_scales {
                for (n, short) in [
                    (0, false),
                    (1234, false),
                    (99, true),
                    (123_456_789, false),
                    (u64::MAX, false),
                ] {
                    let (ui, hud) = frame(size, scale, UiInput::default(), |ui, hud| {
                        credits(ui, hud, n, short);
                    });
                    let what = format!("{n} at {size:?} x{scale}");
                    let [display] = ui.boxes_of(&m.display)[..] else {
                        panic!("{what}: one display");
                    };
                    assert!(inside(display, hud.credits), "{what}");
                    let on = if short {
                        m.ink.credits_short
                    } else {
                        m.ink.credits
                    };
                    let lit = quads_in(&ui, on);
                    assert!(lit.len() >= 2, "{what}: the coins and a figure");
                    assert!(lit.iter().all(|q| inside(*q, display)), "{what}: {lit:?}");
                    let dim = quads_in(&ui, m.ink.credits_zero);
                    assert!(dim.iter().all(|q| inside(*q, display)), "{what}");
                    let number = n.to_string();
                    assert_eq!(dim.len(), 6_usize.saturating_sub(number.len()), "{what}");
                    let texts: Vec<_> = ui.texts().collect();
                    let last = texts.last().unwrap();
                    assert_eq!(last.0, number, "{what}");
                    // No digit is cut off: the text of the figures lies whole in the display (the tenth under
                    // a line holds no ink).
                    let ink = Rect::new(last.1.x, last.1.y, last.1.w, last.1.h * 0.9);
                    assert!(inside(ink, display), "{what}: {ink:?} in {display:?}");
                    if let [zeros, number] = texts[..] {
                        let gap = number.1.x - zeros.1.right();
                        assert!(gap.abs() <= 1.0, "{what}: one row of figures, {gap}");
                    }
                    let other = if short {
                        m.ink.credits
                    } else {
                        m.ink.credits_short
                    };
                    assert!(quads_in(&ui, other).is_empty(), "{what}");
                }
            }
        }
        // The coins of a short purse are the struck ones: another picture, not only another colour.
        let (ui, _) = frame((1920, 1080), 1.0, UiInput::default(), |ui, hud| {
            credits(ui, hud, 50, false);
            credits(ui, hud, 50, true);
        });
        let coins = [m.ink.credits, m.ink.credits_short].map(|c| {
            let c = [c.0, c.1, c.2, c.3];
            let mut all = ui.draw_list().vertices.chunks_exact(4);
            all.find(|q| q[0].color == c).unwrap()[0].uv
        });
        assert_ne!(coins[0], coins[1]);
    }

    /// The clock and the count of units stand in the plate at the top at every offered scale; without a
    /// player the count is not there.
    #[test]
    fn the_plate_at_the_top_holds_the_time_and_the_units() {
        for size in SIZES {
            for &scale in &crate::menu_look::MenuLook::embedded().ui_scales {
                for units in [Some(0), Some(1234), None] {
                    let (ui, hud) = frame(size, scale, UiInput::default(), |ui, hud| {
                        centre(ui, hud, "123:45", units, 4.0);
                    });
                    let texts: Vec<_> = ui.texts().collect();
                    let what = format!("{size:?} x{scale}: {texts:?} in {:?}", hud.centre);
                    assert_eq!(texts[0].0, "123:45", "{what}");
                    let count = units.map(|n: u32| n.to_string());
                    assert_eq!(texts.get(1).map(|t| t.0.to_owned()), count, "{what}");
                    for (_, b) in &texts {
                        let ink = Rect::new(b.x, b.y, b.w, b.h * 0.9);
                        assert!(inside(ink, hud.centre), "{what}");
                    }
                    if let [a, b] = texts[..] {
                        assert!(a.1.right() < b.1.x, "{what}");
                    }
                }
            }
        }
    }

    /// A cell shows its number at every size; one with units has their sign too, one without is dark. The
    /// cell that is pressed is the group that is asked for, an empty one too; beside the cells none.
    #[test]
    fn a_press_on_a_cell_asks_for_its_group() {
        let mut cells = GroupCells::default();
        cells[2] = GroupCell {
            count: 4,
            sign: Some(Sign::Vehicle),
            in_use: false,
        };
        for size in SIZES {
            let mut asked = None;
            let (ui, hud) = frame(size, 1.0, UiInput::default(), |ui, hud| {
                let at = hud.minimap.unwrap();
                asked = groups(ui, &UiInput::default(), hud, &at, &cells);
            });
            assert_eq!(asked, None);
            let at = hud.minimap.unwrap();
            let m = material();
            assert_eq!(ui.boxes_of(&m.group_cell), [at.cells[2]]);
            assert_eq!(ui.boxes_of(&m.group_empty).len(), 8);
            assert!(ui.boxes_of(&m.group_on).is_empty());
            let mut chosen = cells;
            chosen[2].in_use = true;
            let (used, _) = frame(size, 1.0, UiInput::default(), |ui, hud| {
                groups(ui, &UiInput::default(), hud, &at, &chosen);
            });
            assert_eq!(used.boxes_of(&m.group_on), [at.cells[2]], "gold: in use");
            let numbers: Vec<_> = ui.texts().map(|(t, _)| t.to_owned()).collect();
            assert_eq!(numbers.concat(), "123456789");
            for (n, (_, b)) in ui.texts().enumerate() {
                assert!(b.x >= at.cells[n].x && b.right() <= at.cells[n].right());
            }
            let press = |x: f32, y: f32, button: usize| {
                let mut input = UiInput {
                    cursor: Some((x, y)),
                    ..UiInput::default()
                };
                input.pressed[button] = true;
                let mut asked = None;
                frame(size, 1.0, input, |ui, hud| {
                    asked = groups(ui, &input, hud, &at, &cells);
                });
                asked
            };
            for (n, c) in at.cells.iter().enumerate() {
                assert_eq!(press(c.center().0, c.center().1, 0), Some(n));
                assert_eq!(
                    press(c.center().0, c.center().1, 1),
                    None,
                    "the right button"
                );
            }
            assert_eq!(press(at.groups.x + 1.0, at.cells[0].center().1, 0), None);
            assert_eq!(
                press(at.cells[0].right() + 0.5, at.cells[0].center().1, 0),
                None
            );
        }
    }

    /// The rows of a text plate stand in it, its sign beside the first row and clear of the text.
    #[test]
    fn a_text_plate_holds_its_rows_and_its_sign() {
        for size in SIZES {
            for &scale in &crate::menu_look::MenuLook::embedded().ui_scales {
                for look in [quiet_plate(), alert_plate(), notice_plate(None)] {
                    let rows = ["Hold the bridge".to_owned(), "and wait".to_owned()];
                    let mut plate = Rect::default();
                    let (ui, _) = frame(size, scale, UiInput::default(), |ui, hud| {
                        let s = PlateSizes::of(&hud.metrics.mission, hud.scale);
                        plate = text_plate(ui, (50.0, 50.0), &rows, look, &s);
                    });
                    let what = format!("{size:?} x{scale}");
                    assert!(!ui.blocks_pointer_at(plate.center().0, plate.center().1));
                    let texts: Vec<_> = ui.texts().map(|(_, b)| b).collect();
                    for b in &texts {
                        assert!(inside(*b, plate), "{what}: {b:?} in {plate:?}");
                    }
                    assert!(
                        texts[0].bottom() <= texts[1].y + 0.25 * texts[1].h,
                        "{what}"
                    );
                    if let Some((_, ink)) = look.sign {
                        let signs = quads_in(&ui, ink);
                        let sign = signs[0];
                        assert!(inside(sign, plate) && sign.right() < texts[0].x, "{what}");
                    }
                }
            }
        }
    }
}
