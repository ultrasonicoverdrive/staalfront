use super::*;
use crate::sidebar::{Catalog, OwnFactory, PowerReading, Situation, Waiting, model as build_model};
use sf_data::money_look::MoneyLook;
use sf_data::units::{Faction, UnitDefs};
use sf_sim::{BuildingFunction, Command, EntityId, Kind};
use sf_ui::{MouseButton, UiConfig};

const BARRACKS_SLOT: EntityId = EntityId::new(3, 0);

struct Fixture {
    defs: UnitDefs,
    catalog: Catalog,
    look: SidebarLook,
    money: MoneyLook,
}

fn fixture() -> Fixture {
    let defs = UnitDefs::embedded();
    let look = SidebarLook::embedded();
    let catalog = Catalog::build(&defs, Faction::Meridian, &look, sf_sim::BuildSpeed::FULL);
    Fixture {
        defs,
        catalog,
        look,
        money: MoneyLook::embedded(),
    }
}

impl Fixture {
    fn kind(&self, id: &str) -> Kind {
        Kind(self.defs.kind_of(id).unwrap())
    }

    /// Everything a player can have standing, with one barracks.
    fn situation(&self, credits: Option<u64>) -> Situation {
        let mut standing: Vec<Kind> = [
            "construction_center",
            "power_plant",
            "refinery",
            "barracks",
            "vehicle_factory",
            "radar",
            "defence_tower",
            "shipyard",
        ]
        .iter()
        .map(|id| self.kind(id))
        .collect();
        standing.sort();
        Situation {
            standing,
            factories: vec![OwnFactory {
                id: BARRACKS_SLOT,
                function: BuildingFunction::InfantryFactory,
                selected: false,
                view: None,
            }],
            buildings: Vec::new(),
            credits,
            anchor: true,
            ..Situation::default()
        }
    }

    fn model(&self, sit: &Situation, tab: Tab) -> SidebarModel {
        build_model(&self.catalog, sit, tab, None, None, &self.look)
    }

    fn setup(&self) -> Setup<'_> {
        Setup {
            look: &self.look,
            money: &self.money,
            edge_band_px: 4.0,
            minimap: true,
        }
    }
}

fn at(x: f32, y: f32) -> UiInput {
    UiInput {
        cursor: Some((x, y)),
        ..UiInput::default()
    }
}

fn press(mut input: UiInput, button: MouseButton) -> UiInput {
    input.pressed[button as usize] = true;
    input.down[button as usize] = true;
    input
}

struct Frame {
    ui: Ui,
    actions: Vec<Action>,
}

/// Runs one frame of the sidebar in a 1280 x 720 window at scale 1.
fn run(
    f: &Fixture,
    state: &mut SidebarState,
    model: &SidebarModel,
    input: UiInput,
    size: (u32, u32),
) -> Frame {
    let mut ui = Ui::new(UiConfig::default());
    ui.begin_frame(input, size, 1.0);
    let actions = frame(&mut ui, &input, state, model, &f.setup());
    ui.end_frame();
    Frame { ui, actions }
}

fn lay(_: &Fixture, size: (u32, u32)) -> Layout {
    sidebar_layout::layout(
        Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32),
        1.0,
        4.0,
        true,
    )
}

const SIZE: (u32, u32) = (1280, 720);

#[test]
fn a_press_on_a_structure_chooses_it_and_the_ui_keeps_the_click() {
    let f = fixture();
    let model = f.model(&f.situation(Some(1000)), Tab::Structures);
    let l = lay(&f, SIZE);
    let (x, y) = l.slot(1).center();
    let mut state = SidebarState::default();
    let out = run(
        &f,
        &mut state,
        &model,
        press(at(x, y), MouseButton::Left),
        SIZE,
    );
    // Slot 1 is the second structure: the refinery.
    assert_eq!(out.actions, [Action::ChooseStructure(f.kind("refinery"))]);
    // The click is the UI's: no selection box and no order behind it.
    assert!(out.ui.pointer_over_ui());
    assert!(out.ui.press_consumed(MouseButton::Left));
    assert!(out.ui.button_captured(MouseButton::Left));
    // The map would have seen it without the sidebar: the same press elsewhere is not consumed.
    let out = run(
        &f,
        &mut state,
        &model,
        press(at(300.0, 300.0), MouseButton::Left),
        SIZE,
    );
    assert!(out.actions.is_empty());
    assert!(!out.ui.pointer_over_ui());
    assert!(!out.ui.press_consumed(MouseButton::Left));
}

#[test]
fn a_right_press_on_a_structure_puts_the_chosen_one_away_and_orders_nothing() {
    let f = fixture();
    let model = f.model(&f.situation(Some(1000)), Tab::Structures);
    let (x, y) = lay(&f, SIZE).slot(0).center();
    let mut state = SidebarState::default();
    let out = run(
        &f,
        &mut state,
        &model,
        press(at(x, y), MouseButton::Right),
        SIZE,
    );
    assert_eq!(out.actions, [Action::PutAway]);
    assert!(out.ui.press_consumed(MouseButton::Right));
}

#[test]
fn a_press_on_a_unit_queues_it_and_a_right_press_cancels_one() {
    let f = fixture();
    let mut state = SidebarState {
        tab: Tab::Infantry,
        scroll: 0,
    };
    let sit = f.situation(Some(1000));
    let model = f.model(&sit, Tab::Infantry);
    assert_eq!(model.items[0].name, "rifleman");
    let (x, y) = lay(&f, SIZE).slot(0).center();
    let out = run(
        &f,
        &mut state,
        &model,
        press(at(x, y), MouseButton::Left),
        SIZE,
    );
    assert_eq!(
        out.actions,
        [Action::Send(Command::QueueUnit {
            factory: BARRACKS_SLOT,
            kind: f.kind("rifleman")
        })]
    );
    // With nothing queued a right press only keeps the click from the map.
    let out = run(
        &f,
        &mut state,
        &model,
        press(at(x, y), MouseButton::Right),
        SIZE,
    );
    assert!(out.actions.is_empty());
    assert!(out.ui.press_consumed(MouseButton::Right));
}

#[test]
fn a_press_on_a_tab_shows_it_and_a_right_press_does_not() {
    let f = fixture();
    let sit = f.situation(Some(1000));
    let model = f.model(&sit, Tab::Structures);
    let l = lay(&f, SIZE);
    let mut state = SidebarState {
        tab: Tab::Structures,
        scroll: 1,
    };
    for (i, tab) in Tab::ALL.into_iter().enumerate() {
        let (x, y) = l.tabs[i].center();
        let out = run(
            &f,
            &mut state,
            &model,
            press(at(x, y), MouseButton::Left),
            SIZE,
        );
        assert!(out.actions.is_empty());
        assert_eq!(state.tab, tab, "tab {i}");
        assert_eq!(state.scroll, 0);
        assert!(out.ui.press_consumed(MouseButton::Left));
    }
    state.tab = Tab::Structures;
    let (x, y) = l.tabs[2].center();
    run(
        &f,
        &mut state,
        &model,
        press(at(x, y), MouseButton::Right),
        SIZE,
    );
    assert_eq!(state.tab, Tab::Structures);
}

#[test]
fn a_press_on_the_column_between_the_parts_is_consumed_and_does_nothing() {
    let f = fixture();
    let model = f.model(&f.situation(Some(1000)), Tab::Structures);
    let l = lay(&f, SIZE);
    let mut state = SidebarState::default();
    for (x, y) in [
        l.money.center(),
        l.power.center(),
        // Between two tiles, and below the last one.
        (l.slot(0).right() + l.gap * 0.5, l.slot(0).center().1),
        l.slot(10).center(),
    ] {
        let out = run(
            &f,
            &mut state,
            &model,
            press(at(x, y), MouseButton::Left),
            SIZE,
        );
        assert!(out.actions.is_empty(), "({x}, {y})");
        assert!(out.ui.press_consumed(MouseButton::Left), "({x}, {y})");
    }
}

#[test]
fn the_edge_band_and_the_sidebar_do_not_fight() {
    let f = fixture();
    let model = f.model(&f.situation(Some(1000)), Tab::Structures);
    let l = lay(&f, SIZE);
    let mut state = SidebarState::default();
    // The last pixel columns of the window (the band of 4) are not the sidebar's: the UI does not
    // have the pointer there, so the camera scrolls and the cursor shows the scroll arrow.
    let y = l.slot(0).center().1;
    for x in [1276.0, 1277.0, 1279.0] {
        let out = run(
            &f,
            &mut state,
            &model,
            press(at(x, y), MouseButton::Left),
            SIZE,
        );
        assert!(!out.ui.pointer_over_ui(), "x = {x}");
        assert!(out.actions.is_empty());
    }
    // And the last pixel column of the deck (it ends 8 px from the edge) is the deck's.
    let out = run(&f, &mut state, &model, at(l.deck.right() - 1.0, y), SIZE);
    assert!(out.ui.pointer_over_ui());
}

#[test]
fn the_wheel_scrolls_the_items_over_the_column_only() {
    let f = fixture();
    // The deck shows 2 rows of 8; a list of 20 (the structures twice over) scrolls by a row.
    let sit = f.situation(Some(1000));
    let mut model = f.model(&sit, Tab::Structures);
    let (more, words) = (model.items.clone(), model.waiting_words.clone());
    model.items.extend(more);
    model.waiting_words.extend(words);
    model.items.truncate(20);
    model.waiting_words.truncate(20);
    let size = SIZE;
    let l = lay(&f, size);
    assert_eq!(l.rows_visible, 2, "{l:?}");
    assert!(model.items.len() > l.visible_slots());
    let mut state = SidebarState::default();
    let mut wheel = at(l.slot(0).center().0, l.slot(0).center().1);
    wheel.wheel = -1.0;
    let out = run(&f, &mut state, &model, wheel, size);
    assert_eq!(state.scroll, 1);
    assert!(
        out.ui.wheel_consumed(),
        "the wheel over the sidebar is not a zoom"
    );
    // Slot 0 is now the ninth item (one row of 8 on).
    let (x, y) = l.slot(0).center();
    let out = run(
        &f,
        &mut state,
        &model,
        press(at(x, y), MouseButton::Left),
        size,
    );
    assert_eq!(out.actions, [Action::ChooseStructure(model.items[8].kind)]);
    // The wheel elsewhere does not scroll.
    let mut elsewhere = at(300.0, 300.0);
    elsewhere.wheel = -1.0;
    let mut other = SidebarState::default();
    run(&f, &mut other, &model, elsewhere, size);
    assert_eq!(other.scroll, 0);
    // Up again.
    let mut up = at(x, y);
    up.wheel = 2.0;
    run(&f, &mut state, &model, up, size);
    assert_eq!(state.scroll, 0);
}

#[test]
fn a_scroll_past_the_end_after_the_list_shrinks_is_pulled_back() {
    let f = fixture();
    let size = (1280, 500);
    let mut state = SidebarState {
        tab: Tab::Structures,
        scroll: 3,
    };
    // Two items: nothing to scroll.
    let model = f.model(&Situation::default(), Tab::Structures);
    assert!(model.items.len() <= 2);
    run(&f, &mut state, &model, UiInput::default(), size);
    assert_eq!(state.scroll, 0);
}

// ---- what is drawn -------------------------------------------------------------------------------

fn color_array(c: (u8, u8, u8, u8)) -> [u8; 4] {
    [c.0, c.1, c.2, c.3]
}

/// The quads of the draw list in `color`, as rectangles.
fn quads_in(ui: &Ui, color: [u8; 4]) -> Vec<Rect> {
    ui.draw_list()
        .vertices
        .chunks(4)
        .filter(|q| q.len() == 4 && q.iter().all(|v| v.color == color))
        .map(|q| {
            Rect::new(
                q[0].pos[0],
                q[0].pos[1],
                q[2].pos[0] - q[0].pos[0],
                q[2].pos[1] - q[0].pos[1],
            )
        })
        .collect()
}

fn arr(c: Color) -> [u8; 4] {
    [c.0, c.1, c.2, c.3]
}

/// Every quad of the draw list as a rectangle with its colour.
fn quad_rects(ui: &Ui) -> Vec<(Rect, [u8; 4])> {
    ui.draw_list()
        .vertices
        .chunks_exact(4)
        .map(|q| {
            (
                Rect::new(
                    q[0].pos[0],
                    q[0].pos[1],
                    q[2].pos[0] - q[0].pos[0],
                    q[2].pos[1] - q[0].pos[1],
                ),
                q[0].color,
            )
        })
        .collect()
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

/// The shade a steel plate over `rect` is drawn at: the vertex colour of the nine-slice quad at the
/// plate's top-left corner (fix round of WP11.17a: tabs and mode buttons are plates of the theme).
fn plate_shade_at(ui: &Ui, rect: Rect) -> Option<[u8; 4]> {
    quad_rects(ui)
        .into_iter()
        .find(|(r, _)| near(r.x, rect.x) && near(r.y, rect.y))
        .map(|(_, c)| c)
}

/// How many bracket strokes of the theme sit in the corners of `rect` (eight for a lit mode).
fn brackets_at(ui: &Ui, rect: Rect) -> usize {
    let bracket = arr(ui.theme().states.bracket);
    quad_rects(ui)
        .into_iter()
        .filter(|(r, c)| {
            *c == bracket
                && (near(r.x, rect.x) || near(r.right(), rect.right()))
                && (near(r.y, rect.y) || near(r.bottom(), rect.bottom()))
        })
        .count()
}

/// The accent underline of a shown tab along the bottom of `rect`.
fn underline_at(ui: &Ui, rect: Rect) -> bool {
    let accent = arr(ui.accent_color());
    let seam = ui.scale().round().max(1.0);
    quad_rects(ui).into_iter().any(|(r, c)| {
        c == accent
            && near(r.x, rect.x + seam)
            && near(r.bottom(), rect.bottom() - seam)
            && near(r.w, rect.w - 2.0 * seam)
    })
}

#[test]
fn every_item_is_drawn_with_the_colour_of_its_own_picture() {
    let f = fixture();
    let model = f.model(&f.situation(Some(1000)), Tab::Structures);
    let l = lay(&f, SIZE);
    let mut state = SidebarState::default();
    let out = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    for (n, item) in model.items.iter().enumerate().take(l.visible_slots()) {
        let c = item.picture.color;
        let quads = quads_in(&out.ui, [c.0, c.1, c.2, 255]);
        let slot = l.slot(n);
        // The picture of the item lies inside its own slot and in no other.
        assert_eq!(quads.len(), 1, "{}", item.name);
        let q = quads[0];
        assert!(
            q.x >= slot.x
                && q.right() <= slot.right()
                && q.y >= slot.y
                && q.bottom() <= slot.bottom(),
            "{}: {q:?} not in slot {n} {slot:?}",
            item.name
        );
    }
}

#[test]
fn the_progress_bar_is_as_long_as_the_progress_and_turns_to_the_waiting_colour() {
    let f = fixture();
    let mut model = f.model(&f.situation(Some(1000)), Tab::Structures);
    // Item 0 is 40 % along, item 1 is 75 % along and waits for credits.
    model.items[0].progress = Some(400);
    model.items[1].progress = Some(750);
    model.items[1].waiting = Some(Waiting::Credits);
    model.waiting_words[1] = Some("no credits".to_owned());
    let l = lay(&f, SIZE);
    let mut state = SidebarState::default();
    let out = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    let fill = quads_in(&out.ui, color_array(f.look.colors.bar_fill));
    let waiting = quads_in(&out.ui, color_array(f.look.colors.bar_waiting));
    assert_eq!(fill.len(), 1);
    assert_eq!(waiting.len(), 1);
    // 94 px wide tiles: 40 % = 38 px (37.6 rounded), 75 % = 71 px (70.5 rounded).
    assert_eq!(fill[0].w, (l.tile.0 * 0.4).round());
    assert_eq!(waiting[0].w, (l.tile.0 * 0.75).round());
    // Each at the bottom edge of its own tile.
    assert_eq!(fill[0].bottom(), l.slot(0).bottom());
    assert_eq!(waiting[0].bottom(), l.slot(1).bottom());
    assert_eq!(fill[0].x, l.slot(0).x);
    assert_eq!(waiting[0].x, l.slot(1).x);
    // Items without progress have no bar.
    let backs = quads_in(&out.ui, color_array(f.look.colors.bar_back));
    assert_eq!(backs.len(), 2);
}

#[test]
fn an_item_in_a_power_shortage_has_its_own_bar_colour_and_says_so() {
    let f = fixture();
    let mut model = f.model(&f.situation(Some(100_000)), Tab::Structures);
    // Item 0 is 40 % along at full speed, item 1 is 75 % along in a shortage, item 2 waits for credits.
    model.items[0].progress = Some(400);
    model.items[1].progress = Some(750);
    model.items[1].low_power = true;
    model.waiting_words[1] = Some("low power".to_owned());
    model.items[2].progress = Some(200);
    model.items[2].waiting = Some(Waiting::Credits);
    model.waiting_words[2] = Some("no credits".to_owned());
    let l = lay(&f, SIZE);
    let mut state = SidebarState::default();
    let out = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    let fill = quads_in(&out.ui, color_array(f.look.colors.bar_fill));
    let low = quads_in(&out.ui, color_array(f.look.colors.bar_low));
    let waiting = quads_in(&out.ui, color_array(f.look.colors.bar_waiting));
    assert_eq!((fill.len(), low.len(), waiting.len()), (1, 1, 1));
    assert_eq!(fill[0].x, l.slot(0).x);
    assert_eq!(low[0].x, l.slot(1).x);
    assert_eq!(low[0].w, (l.tile.0 * 0.75).round());
    assert_eq!(waiting[0].x, l.slot(2).x);
    // The words sit on the right of the price line, in the warning colour, like "no credits".
    let warn = color_array(f.look.colors.warn);
    let glyphs_in = |slot: usize| {
        let s = l.slot(slot);
        out.ui
            .draw_list()
            .vertices
            .chunks(4)
            .filter(|q| {
                q.len() == 4
                    && q[0].color == warn
                    && q[0].pos[0] >= s.x
                    && q[2].pos[0] <= s.right()
                    && q[0].pos[1] >= s.y
                    && q[2].pos[1] <= s.bottom()
            })
            .count()
    };
    // WP11.17i: a 52 px tile has no room for the price and the words, so a sign stands there in the
    // warning colour (no other quad of the tile has it, since everything is affordable): nothing at
    // full speed, the wedge of four steps in a shortage, two strokes for an item that waits. The
    // tooltip says it in words.
    assert_eq!([0, 1, 2].map(glyphs_in), [0, 4, 2]);
    // The bar of the item that waits is broken into dashes, the others are whole.
    let gaps = quads_in(&out.ui, color_array(f.look.colors.tile_back));
    let gaps_in = |slot: usize| {
        let bar = bar_rect(&l, l.slot(slot));
        gaps.iter()
            .filter(|g| g.y == bar.y && bar.contains(g.x, g.y))
            .count()
    };
    assert_eq!(
        [0, 1, 2].map(gaps_in),
        [0, 0, 1],
        "20 % of 52 px: 4 on, 2 off, 4 on"
    );
    let lines = tooltip_lines(&model.items[1], model.waiting_words[1].as_deref(), &f.look);
    assert_eq!(lines.last(), Some(&("low power".to_owned(), true)));
    let lines = tooltip_lines(&model.items[2], model.waiting_words[2].as_deref(), &f.look);
    assert_eq!(lines.last(), Some(&("no credits".to_owned(), true)));
}

#[test]
fn the_chosen_structure_gets_a_ring_and_the_others_do_not() {
    let f = fixture();
    let sit = f.situation(Some(1000));
    let mut model = f.model(&sit, Tab::Structures);
    let ring = color_array(f.look.colors.tile_chosen);
    let mut state = SidebarState::default();
    let plain = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    assert!(quads_in(&plain.ui, ring).is_empty());
    model.chosen = Some(model.items[2].kind);
    let chosen = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    let sides = quads_in(&chosen.ui, ring);
    assert_eq!(sides.len(), 4);
    let slot = lay(&f, SIZE).slot(2);
    assert!(
        sides.iter().all(|r| slot.contains(r.x, r.y)),
        "{sides:?} in {slot:?}"
    );
}

#[test]
fn the_credits_the_power_bar_and_the_tabs_are_drawn() {
    let f = fixture();
    let sit = f.situation(Some(1234));
    let model = f.model(&sit, Tab::Structures);
    let mut state = SidebarState::default();
    let l = lay(&f, SIZE);
    let out = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    // The shown tab carries the accent underline, the others not; all four are steel plates.
    for (i, tab) in l.tabs.iter().enumerate() {
        assert_eq!(underline_at(&out.ui, *tab), i == 0, "tab {i}");
        assert!(plate_shade_at(&out.ui, *tab).is_some(), "tab {i}");
    }
    // No power rules: the neutral frame (four strokes), no fill.
    assert_eq!(
        quads_in(&out.ui, color_array(f.look.colors.power_neutral)).len(),
        4
    );
    assert!(quads_in(&out.ui, color_array(f.look.colors.power_fill)).is_empty());
    // The money text sits in the money block; the glyphs come from the same atlas as every text.
    let text_quads_in_money = out
        .ui
        .draw_list()
        .vertices
        .chunks(4)
        .filter(|q| {
            q.len() == 4
                && q[0].pos[0] >= l.money.x
                && q[2].pos[0] <= l.money.right()
                && q[0].pos[1] >= l.money.y
                && q[2].pos[1] <= l.money.bottom()
                && q[0].color == [240, 200, 70, 255]
        })
        .count();
    assert_eq!(text_quads_in_money, "Credits 1234".replace(' ', "").len());
    // A power reading fills the bar in proportion, in the low colour when more is used than made.
    let mut m = model.clone();
    m.power = Some(PowerReading {
        made: 200,
        used: 50,
    });
    let out = run(&f, &mut state, &m, at(10.0, 10.0), SIZE);
    let fill = quads_in(&out.ui, color_array(f.look.colors.power_fill));
    assert_eq!(fill.len(), 1);
    assert_eq!(fill[0].w, (l.power.w * 0.25).round());
    // (The low colour is also the colour of an unaffordable price, so count against the frame
    // before.)
    let low = |ui: &Ui| quads_in(ui, color_array(f.look.colors.power_low)).len();
    let before = low(&out.ui);
    m.power = Some(PowerReading { made: 20, used: 50 });
    let out = run(&f, &mut state, &m, at(10.0, 10.0), SIZE);
    assert_eq!(low(&out.ui), before + 1);
    assert!(quads_in(&out.ui, color_array(f.look.colors.power_fill)).is_empty());
    // N4 of the second review: low power has the wedge of the tiles too, at the bar's left end, so the
    // colour does not stand alone; enough power has none.
    let side = sign_side(&f.look, l.scale);
    let sign = |ui: &Ui| {
        quads_in(ui, color_array(f.look.colors.text))
            .into_iter()
            .filter(|q| l.power.contains(q.x, q.y) && q.right() <= l.power.x + 2.0 * side + 4.0)
            .count()
    };
    let parts = StateSign::Slow.parts(Rect::new(0.0, 0.0, side, side)).len();
    assert_eq!(sign(&out.ui), parts);
    m.power = Some(PowerReading {
        made: 200,
        used: 50,
    });
    let out = run(&f, &mut state, &m, at(10.0, 10.0), SIZE);
    assert_eq!(sign(&out.ui), 0);
}

#[test]
fn an_empty_tab_says_what_it_needs() {
    let f = fixture();
    let model = f.model(&Situation::default(), Tab::Vessels);
    assert!(model.items.is_empty());
    assert_eq!(model.empty_hint.as_deref(), Some("Needs a shipyard"));
    let mut state = SidebarState {
        tab: Tab::Vessels,
        scroll: 0,
    };
    let empty = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    let mut with_items = SidebarState::default();
    let busy = run(
        &f,
        &mut with_items,
        &f.model(&f.situation(Some(1)), Tab::Structures),
        at(10.0, 10.0),
        SIZE,
    );
    // A hint (a few text quads) and no tiles at all, against many quads with items.
    assert!(empty.ui.draw_list().quad_count() < busy.ui.draw_list().quad_count());
    assert!(quads_in(&empty.ui, color_array(f.look.colors.tile_back)).is_empty());
}

#[test]
fn the_sidebar_survives_every_size_and_scale() {
    let f = fixture();
    let sit = f.situation(Some(1000));
    let model = f.model(&sit, Tab::Structures);
    for size in [
        (1280, 720),
        (1920, 1080),
        (800, 600),
        (300, 200),
        (100, 100),
        (0, 0),
    ] {
        for dpi in [0.5, 1.0, 2.0] {
            let mut ui = Ui::new(UiConfig::default());
            let input = press(at(size.0 as f32 - 20.0, 40.0), MouseButton::Left);
            ui.begin_frame(input, size, dpi);
            let mut state = SidebarState::default();
            let _ = frame(&mut ui, &input, &mut state, &model, &f.setup());
            ui.end_frame();
        }
    }
}

// ---- The Repair and Sell buttons (WP6.6) --------------------------------------------------------

use crate::repair_mode::ToolMode;

#[test]
fn a_left_click_on_a_tool_button_switches_its_mode_and_a_right_click_leaves_it() {
    let f = fixture();
    let model = f
        .model(&f.situation(Some(1000)), Tab::Structures)
        .with_tools(None);
    let l = lay(&f, SIZE);
    let mut state = SidebarState::default();
    for (mode, rect) in [(ToolMode::Repair, l.tools[0]), (ToolMode::Sell, l.tools[1])] {
        let (x, y) = rect.center();
        let out = run(
            &f,
            &mut state,
            &model,
            press(at(x, y), MouseButton::Left),
            SIZE,
        );
        assert_eq!(out.actions, [Action::ToggleMode(mode)]);
        let out = run(
            &f,
            &mut state,
            &model,
            press(at(x, y), MouseButton::Right),
            SIZE,
        );
        assert_eq!(out.actions, [Action::LeaveMode]);
    }
    // A press on a button is the UI's: it changes no tab.
    assert_eq!(state.tab, Tab::Structures);
}

#[test]
fn the_buttons_do_nothing_in_a_world_without_repair_rules() {
    let f = fixture();
    // `model.tools` is `None` there: the buttons are drawn dim and are silent.
    let model = f.model(&f.situation(Some(1000)), Tab::Structures);
    assert!(model.tools.is_none());
    let l = lay(&f, SIZE);
    let mut state = SidebarState::default();
    for rect in l.tools {
        let (x, y) = rect.center();
        for button in [MouseButton::Left, MouseButton::Right] {
            let out = run(&f, &mut state, &model, press(at(x, y), button), SIZE);
            assert!(out.actions.is_empty());
        }
    }
}

#[test]
fn the_button_of_the_mode_that_is_on_is_lit_and_the_others_are_not() {
    let f = fixture();
    let base = f.model(&f.situation(Some(1000)), Tab::Structures);
    let l = lay(&f, SIZE);
    let mut state = SidebarState::default();
    let st = sf_ui::Theme::embedded().states;
    let buttons = [l.tools[0], l.tools[1], l.repeat];
    // A lit mode is the pressed plate with the four corner brackets (no accent fill).
    let lit = |ui: &Ui| -> Vec<Rect> {
        buttons
            .into_iter()
            .filter(|r| brackets_at(ui, *r) == 8)
            .collect()
    };
    // No mode: both at rest.
    let out = run(
        &f,
        &mut state,
        &base.clone().with_tools(None),
        at(10.0, 10.0),
        SIZE,
    );
    assert!(lit(&out.ui).is_empty());
    assert_eq!(
        plate_shade_at(&out.ui, l.tools[0]),
        Some(arr(st.idle_shade))
    );
    assert_eq!(
        plate_shade_at(&out.ui, l.tools[1]),
        Some(arr(st.idle_shade))
    );
    // The repeat button on the structures tab, which has no factory: at rest too, with the dim label.
    assert_eq!(plate_shade_at(&out.ui, l.repeat), Some(arr(st.idle_shade)));
    assert!(quads_in(&out.ui, arr(st.hatch)).is_empty(), "no hatch");
    let dim = quads_in(&out.ui, arr(ui_dim()));
    assert_eq!(
        dim.iter().filter(|q| l.repeat.contains(q.x, q.y)).count(),
        4
    );
    // Sell on: the second button is lit, the first at rest.
    let out = run(
        &f,
        &mut state,
        &base.clone().with_tools(Some(ToolMode::Sell)),
        at(10.0, 10.0),
        SIZE,
    );
    assert_eq!(lit(&out.ui), [l.tools[1]]);
    assert_eq!(
        plate_shade_at(&out.ui, l.tools[1]),
        Some(arr(st.pressed_shade))
    );
    assert_eq!(
        plate_shade_at(&out.ui, l.tools[0]),
        Some(arr(st.idle_shade))
    );
    // Repair on: the first.
    let out = run(
        &f,
        &mut state,
        &base.with_tools(Some(ToolMode::Repair)),
        at(10.0, 10.0),
        SIZE,
    );
    assert_eq!(lit(&out.ui), [l.tools[0]]);
}

#[test]
fn a_left_press_on_the_repeat_button_flips_the_repeat_of_the_factory_of_the_open_tab() {
    let f = fixture();
    let l = lay(&f, SIZE);
    let (x, y) = l.repeat.center();
    let mut state = SidebarState::default();
    // The structures tab has no factory: the button is silent.
    let none = f.model(&f.situation(Some(1000)), Tab::Structures);
    assert!(none.repeat.is_none());
    for button in [MouseButton::Left, MouseButton::Right] {
        let out = run(&f, &mut state, &none, press(at(x, y), button), SIZE);
        assert!(out.actions.is_empty());
    }
    // The infantry tab: a left press switches the barracks on, and off again once it is on.
    let mut model = f.model(&f.situation(Some(1000)), Tab::Infantry);
    let out = run(
        &f,
        &mut state,
        &model,
        press(at(x, y), MouseButton::Left),
        SIZE,
    );
    assert_eq!(
        out.actions,
        [Action::Send(Command::SetRepeat {
            factory: BARRACKS_SLOT,
            on: true
        })]
    );
    model.repeat = Some(crate::sidebar::RepeatButton {
        factory: BARRACKS_SLOT,
        on: true,
    });
    let out = run(
        &f,
        &mut state,
        &model,
        press(at(x, y), MouseButton::Left),
        SIZE,
    );
    assert_eq!(
        out.actions,
        [Action::Send(Command::SetRepeat {
            factory: BARRACKS_SLOT,
            on: false
        })]
    );
    // A right press does nothing, and the press is the UI's: no tab changes.
    let out = run(
        &f,
        &mut state,
        &model,
        press(at(x, y), MouseButton::Right),
        SIZE,
    );
    assert!(out.actions.is_empty());
    assert_eq!(state.tab, Tab::Structures);
}

#[test]
fn the_repeat_button_is_lit_while_the_factory_repeats() {
    let f = fixture();
    let l = lay(&f, SIZE);
    let idle = arr(sf_ui::Theme::embedded().states.idle_shade);
    let mut state = SidebarState::default();
    let mut model = f.model(&f.situation(Some(1000)), Tab::Infantry);
    let out = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    assert_eq!(brackets_at(&out.ui, l.repeat), 0);
    assert_eq!(plate_shade_at(&out.ui, l.repeat), Some(idle));
    model.repeat = Some(crate::sidebar::RepeatButton {
        factory: BARRACKS_SLOT,
        on: true,
    });
    let out = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    assert_eq!(brackets_at(&out.ui, l.repeat), 8);
    // The accent is never the fill of the control: no quad in the old lit colour covers it.
    let c = &f.look.colors;
    assert!(quads_in(&out.ui, color_array(c.tool_active)).is_empty());
}

#[test]
fn an_item_of_a_repeating_factory_wears_the_loop_sign() {
    let f = fixture();
    let c = &f.look.colors;
    let mut state = SidebarState::default();
    let mut model = f.model(&f.situation(Some(1000)), Tab::Infantry);
    assert!(model.items.len() >= 2);
    model.items[0].repeating = true;
    let l = lay(&f, SIZE);
    let out = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    // Only the repeating item has the badge, at the top left of its picture (tool_active colour).
    let lit = quads_in(&out.ui, color_array(c.tool_active));
    assert_eq!(lit.len(), 1);
    let slot = l.slot(0);
    assert!(lit[0].x >= slot.x && lit[0].y >= slot.y && lit[0].right() < slot.right());
}

fn meets(a: Rect, b: Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

#[test]
fn the_loop_sign_never_covers_the_label_of_its_picture() {
    let f = fixture();
    let sit = f.situation(Some(1000));
    let mut labels = std::collections::BTreeSet::new();
    for tab in [Tab::Structures, Tab::Infantry, Tab::Vehicles, Tab::Vessels] {
        for item in &f.model(&sit, tab).items {
            labels.insert(item.picture.label.clone());
        }
    }
    assert!(labels.contains("RIFLE") && labels.len() >= 10);
    let mut touching_at_ten = std::collections::BTreeSet::new();
    for size in [(1280, 720), (1920, 1080), (800, 600)] {
        for scale in [0.5f32, 1.0, 1.5, 2.0] {
            let mut ui = Ui::new(UiConfig::default());
            ui.begin_frame(at(0.0, 0.0), size, f64::from(scale));
            let l = sidebar_layout::layout(
                Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32),
                scale,
                4.0,
                true,
            );
            let picture = picture_rect(&l, l.slot(0));
            let sign = loop_sign_rect(&ui, &f.look, scale, picture);
            for label in &labels {
                let r = label_rect(&ui, &f.look, scale, picture, label, true);
                assert!(
                    !meets(sign, r),
                    "{label} at {size:?} x{scale}: sign {sign:?} meets label {r:?}"
                );
                // The moved label does not touch the count badge for a count of 1 to 9 (not at half scale,
                // where the picture is too small). Two digits are a measured gap, pinned below.
                // (A compact tile is under 60 px wide, and its widest labels reach the badge by 3 px: a
                // gap, only for a role with no picture, and the shipped roles all have one.)
                if scale == 1.0 && picture.w >= 60.0 {
                    for count in [1u8, 9] {
                        let badge = count_badge_rect(&ui, &f.look, scale, picture, count);
                        assert!(
                            !meets(badge, r),
                            "{label} at {size:?} x{scale}: badge {badge:?} meets label {r:?}"
                        );
                    }
                }
                if size == (1920, 1080) && scale == 1.0 {
                    let badge = count_badge_rect(&ui, &f.look, scale, picture, 10);
                    if meets(badge, r) {
                        touching_at_ten.insert(label.clone());
                    }
                }
                // The label stays inside the picture; at half scale the picture (about 19 px high) is too
                // small for a sign and a label, there only the first claim holds. A label wider than its
                // picture (a compact tile, or a big scale) is not drawn at all (`draw_tile_under`).
                if scale == 1.0 && picture.w >= 60.0 && r.w <= picture.w {
                    assert!(
                        r.x >= picture.x && r.right() <= picture.right(),
                        "{label} {r:?}"
                    );
                    assert!(
                        r.y >= picture.y && r.bottom() <= picture.bottom(),
                        "{label} {r:?}"
                    );
                }
            }
        }
    }
    // At the full metrics (60 px tiles) a count of ten does not reach into the box of any label; a
    // label that would meet a badge is not drawn at all (`draw_tile_under`).
    assert!(touching_at_ten.is_empty(), "{touching_at_ten:?}");
}

/// WP11.17a: no text of the sidebar is drawn under 12 physical pixels at 1536 x 864 (the loop sign was
/// 8 px before the floor of the theme), on every tab and at every UI scale the settings offer.
#[test]
fn no_sidebar_text_is_under_12_physical_pixels_at_1536_by_864() {
    let f = fixture();
    let sit = f.situation(Some(1000));
    for tab in Tab::ALL {
        let model = f.model(&sit, tab);
        for scale in [0.75_f32, 1.0, 1.25, 1.5, 2.0] {
            let mut ui = Ui::new(UiConfig {
                scale,
                ..UiConfig::default()
            });
            let input = at(10.0, 10.0);
            ui.begin_frame(input, (1536, 864), 1.0);
            let mut state = SidebarState {
                tab,
                ..SidebarState::default()
            };
            let _ = frame(&mut ui, &input, &mut state, &model, &f.setup());
            ui.end_frame();
            let smallest = ui.smallest_text_px();
            assert!(smallest >= 12.0, "{tab:?} at {scale}: {smallest} px");
        }
    }
}

/// Fix round of WP11.17a: at every UI scale the settings offer, on every tab, with a repeating item
/// that has a count, an item that waits and one that is under way, no two texts of the sidebar meet
/// and none leaves the column (the 12 px floor makes text larger than the boxes made for it at 0.75;
/// what gives way is written in `docs/rules/ui_theme.md`). With the build pictures (WP11.17h) too,
/// where an idle item's name is only in the tooltip.
#[test]
fn no_two_texts_meet_and_none_leaves_the_column_at_every_offered_scale() {
    let f = fixture();
    let sit = f.situation(Some(1000));
    for (size, pictured) in [
        ((1280u32, 720u32), false),
        ((1920, 1080), false),
        ((1280, 720), true),
        ((1920, 1080), true),
    ] {
        for &scale in &crate::menu_look::MenuLook::embedded().ui_scales {
            for tab in Tab::ALL {
                let mut model = f.model(&sit, tab);
                if let Some(item) = model.items.get_mut(0) {
                    item.repeating = true;
                    item.count = 3;
                    item.progress = Some(400);
                }
                if model.items.len() > 1 {
                    model.items[1].progress = Some(750);
                    model.items[1].waiting = Some(Waiting::Credits);
                    model.waiting_words[1] = Some(f.look.words.waiting_credits.clone());
                }
                let mut ui = Ui::new(UiConfig {
                    scale,
                    ..UiConfig::default()
                });
                let set = pictured.then(|| {
                    crate::sidebar_pictures::TilePictures::load(
                        &assets(),
                        &f.defs,
                        Faction::Meridian,
                        ui.atlas_mut(),
                    )
                    .unwrap()
                });
                let pictures = set.as_ref().map(|set| crate::sidebar_pictures::Pictures {
                    set,
                    tint: Color(191, 47, 47, 255),
                });
                let input = at(10.0, 10.0);
                ui.begin_frame(input, size, 1.0);
                let mut state = SidebarState {
                    tab,
                    ..SidebarState::default()
                };
                let _ =
                    frame_with_pictures(&mut ui, &input, &mut state, &model, &f.setup(), pictures);
                let l = sidebar_layout::layout(ui.screen(), ui.scale(), 4.0, true);
                // The resources plate's own readout is not the deck's text
                // (`the_resources_plate_holds_its_texts_at_every_offered_scale`).
                let boxes: Vec<Rect> = ui
                    .text_boxes()
                    .iter()
                    .copied()
                    .filter(|b| !l.resources.contains(b.x, b.y))
                    .collect();
                assert!(!boxes.is_empty());
                let what = format!("{tab:?} at {size:?} x{scale}, pictures {pictured}");
                for b in &boxes {
                    assert!(
                        b.x >= l.deck.x
                            && b.right() <= l.deck.right()
                            && b.y >= l.deck.y
                            && b.bottom() <= l.deck.bottom(),
                        "{what}: {b:?} leaves the column {:?}",
                        l.deck
                    );
                }
                for (i, a) in boxes.iter().enumerate() {
                    for b in &boxes[i + 1..] {
                        assert!(!meets(*a, *b), "{what}: {a:?} meets {b:?}");
                    }
                }
            }
        }
    }
}

/// The WCAG luminance of `fg` laid over `back` (alpha blended in linear light, as the frame does).
fn over(fg: (u8, u8, u8, u8), back: f32) -> f32 {
    let a = f32::from(fg.3) / 255.0;
    sf_ui::theme::luminance_srgb(Color(fg.0, fg.1, fg.2, 255)) * a + back * (1.0 - a)
}

fn lum(c: (u8, u8, u8, u8)) -> f32 {
    sf_ui::theme::luminance_srgb(Color(c.0, c.1, c.2, 255))
}

fn assets() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

/// Fix round of WP11.17a: the sidebar draws its colours from `sidebar.ron`, the contrast check of the
/// theme reads `ui_theme.ron`. Until 11.17i makes the sidebar refer to theme colours by name, this ties
/// the shared ones together and checks every text pair the sidebar draws against the theme's numbers
/// (body text 4.5:1).
#[test]
fn the_sidebar_colours_are_the_theme_s_and_readable() {
    let f = fixture();
    let t = sf_ui::Theme::embedded();
    let c = &f.look.colors;
    let rgba = |x: Color| (x.0, x.1, x.2, x.3);
    assert_eq!(c.text, rgba(t.text.body), "colors.text = text.body");
    assert_eq!(
        c.power_back,
        rgba(t.materials.canvas.dark),
        "power_back = the canvas seam"
    );
    let need = u32::from(t.contrast.body_x100);
    // The brightest picture any item of any tab shows (the count badge is translucent over it).
    let sit = f.situation(Some(1000));
    let brightest_picture = Tab::ALL
        .into_iter()
        .flat_map(|tab| f.model(&sit, tab).items)
        .map(|i| lum((i.picture.color.0, i.picture.color.1, i.picture.color.2, 255)))
        .fold(0.0f32, f32::max);
    // With the build pictures (WP11.17h) the badge lies over a picture: its brightest texel of
    // either faction's set (the glyph of an infantry picture is white).
    let brightest_texel = [Faction::Meridian, Faction::Veyran]
        .into_iter()
        .flat_map(|faction| {
            let mut atlas = sf_ui::Atlas::default();
            let set = crate::sidebar_pictures::TilePictures::load(
                &assets(),
                &f.defs,
                faction,
                &mut atlas,
            )
            .unwrap();
            let kinds: Vec<Kind> = f.defs.units().iter().map(|d| Kind(d.kind)).collect();
            kinds
                .into_iter()
                .filter_map(|k| set.sprite(k))
                .flat_map(|s| {
                    let r = s.color;
                    (r.y..r.y + r.h)
                        .flat_map(move |y| (r.x..r.x + r.w).map(move |x| (x, y)))
                        .map(|(x, y)| atlas.texel(x, y))
                        .filter(|t| t[3] >= 128)
                        .map(|t| lum((t[0], t[1], t[2], 255)))
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        })
        .fold(0.0f32, f32::max);
    let badge = over(c.badge_back, brightest_picture.max(brightest_texel));
    let canvas = lum(rgba(t.materials.canvas.base));
    let mut pairs: Vec<(&str, f32, f32)> = vec![
        // Also the name of an idle pictured item, in the strip (WP11.17h fix round).
        ("text on tile_back", lum(c.text), lum(c.tile_back)),
        ("text on strip_back", lum(c.text), lum(c.strip_back)),
        ("text on power_fill", lum(c.text), lum(c.power_fill)),
        ("text on power_low", lum(c.text), lum(c.power_low)),
        ("warn on strip_back", lum(c.warn), lum(c.strip_back)),
        ("text on the count badge", lum(c.text), badge),
        ("text_dim on tile_back", lum(c.text_dim), lum(c.tile_back)),
        ("text_dim on power_back", lum(c.text_dim), lum(c.power_back)),
        ("text_dim on canvas", lum(c.text_dim), canvas),
        ("warn on tile_back", lum(c.warn), lum(c.tile_back)),
        (
            "tile_back on the loop sign",
            lum(c.tile_back),
            lum(c.tool_active),
        ),
        ("text on power_back", lum(c.text), lum(c.power_back)),
    ];
    for (credits, waiting) in [(1000, false), (0, false), (1000, true)] {
        let fg = crate::money_view::readout_color(&f.money, credits, waiting);
        pairs.push(("credits on power_back", lum(rgba(fg)), lum(c.power_back)));
    }
    for (what, a, b) in pairs {
        let got = sf_ui::theme::contrast_x100(a, b);
        assert!(got >= need, "{what}: {}.{:02}:1", got / 100, got % 100);
    }
}

/// Fix round of WP11.17a: the labels of the tabs and the mode buttons are upper case in the theme's
/// compact face at every offered UI scale (the body face fell back to "Structures" and "Repair" as
/// written beside "INFANTRY").
#[test]
fn the_tab_and_mode_labels_fit_upper_case_in_the_compact_face() {
    let f = fixture();
    for &scale in &crate::menu_look::MenuLook::embedded().ui_scales {
        let mut ui = Ui::new(UiConfig {
            scale,
            ..UiConfig::default()
        });
        ui.begin_frame(UiInput::default(), (1280, 720), 1.0);
        let l = sidebar_layout::layout(ui.screen(), ui.scale(), 4.0, true);
        let face = ui.theme().type_.compact_label_face;
        let px = f32::from(f.look.text_px) * ui.scale();
        let labels = [
            (&f.look.tab_labels.0, l.tabs[0]),
            (&f.look.tab_labels.1, l.tabs[1]),
            (&f.look.tab_labels.2, l.tabs[2]),
            (&f.look.tab_labels.3, l.tabs[3]),
            (&f.look.tool_labels.0, l.tools[0]),
            (&f.look.tool_labels.1, l.tools[1]),
            (&f.look.words.repeat, l.repeat),
        ];
        for (label, rect) in labels {
            let (text, _) = ui.fit_label_in(face, label, px, rect.w);
            assert_eq!(text, label.to_uppercase(), "x{scale}: {label} in {rect:?}");
        }
    }
}

fn ui_dim() -> Color {
    sf_ui::Theme::embedded().text.dim
}

/// S1 of the first review: normal progress, low power and waiting differ in luminance as well as in
/// hue, by 1.4 : 1 or more on the bar's back, and each sign is a shape of its own.
#[test]
fn the_three_bars_differ_in_luminance_and_the_signs_in_shape() {
    let c = SidebarLook::embedded().colors;
    let back = lum(c.tile_back);
    let mut bars = [c.bar_waiting, c.bar_fill, c.bar_low].map(|b| over(b, back));
    assert!(bars[0] < bars[1] && bars[1] < bars[2], "{bars:?}");
    bars.sort_by(f32::total_cmp);
    for pair in bars.windows(2) {
        let ratio = sf_ui::theme::contrast_x100(pair[1], pair[0]);
        assert!(ratio >= 140, "{ratio}: {bars:?}");
    }
    let at = Rect::new(10.0, 20.0, 8.0, 8.0);
    let waits = StateSign::Waits.parts(at);
    assert_eq!(
        waits,
        [
            Rect::new(10.0, 20.0, 3.0, 8.0),
            Rect::new(15.0, 20.0, 3.0, 8.0)
        ]
    );
    let slow = StateSign::Slow.parts(at);
    assert_eq!(
        slow.iter().map(|r| r.w).collect::<Vec<_>>(),
        [8.0, 6.0, 4.0, 2.0]
    );
    assert!(slow.windows(2).all(|p| p[0].bottom() == p[1].y));
}

/// L1 of the first review: the price is in the main text colour at 13 px on the strip's own dark back.
#[test]
fn the_price_is_in_the_main_text_colour_on_a_dark_strip() {
    let f = fixture();
    let c = &f.look.colors;
    let model = f.model(&f.situation(Some(100_000)), Tab::Structures);
    let l = lay(&f, SIZE);
    let mut ui = Ui::new(UiConfig::default());
    ui.record_texts();
    let input = at(10.0, 10.0);
    ui.begin_frame(input, SIZE, 1.0);
    frame(
        &mut ui,
        &input,
        &mut SidebarState::default(),
        &model,
        &f.setup(),
    );
    ui.end_frame();
    let backs = quads_in(&ui, color_array(c.strip_back));
    let light = quads_in(&ui, color_array(c.text));
    for (n, item) in model.items.iter().enumerate().take(l.visible_slots()) {
        let strip = strip_rect(&l, l.slot(n));
        assert!(backs.contains(&strip), "slot {n}");
        let price = item.cost.to_string();
        let (_, at) = ui
            .texts()
            .find(|(t, b)| *t == price && strip.contains(b.x, b.y))
            .expect("the price");
        assert_eq!(at.h, ui.measure_face(Face::Display, &price, 13.0, 0.0).1);
        let glyphs = light.iter().filter(|q| strip.contains(q.x, q.y)).count();
        assert_eq!(glyphs, price.len(), "slot {n}");
    }
    let ratio = sf_ui::theme::contrast_x100(lum(c.text), lum(c.strip_back));
    assert!(ratio >= 700, "{ratio}");
    // L3: a world without power rules has a dash where the numbers stand.
    assert!(model.power.is_none());
    let (_, at) = ui.texts().find(|(t, _)| *t == "Power: –").expect("a dash");
    assert!(l.power.contains(at.x, at.y) && l.power.contains(at.right(), at.bottom()));
}

/// S4 of the first review: the mark is drawn for a list of more than 16 items and only then.
#[test]
fn a_long_tab_draws_its_scroll_mark() {
    let f = fixture();
    let mut model = f.model(&f.situation(Some(1000)), Tab::Structures);
    let thumb = color_array(f.look.colors.scroll_thumb);
    let l = lay(&f, SIZE);
    let mark = |ui: &Ui| -> Vec<Rect> {
        let right = |q: &Rect| q.x >= l.area.right() && q.x < l.deck.right();
        quads_in(ui, thumb).into_iter().filter(right).collect()
    };
    let mut state = SidebarState::default();
    assert!(model.items.len() <= 16);
    let out = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    assert!(mark(&out.ui).is_empty());
    let (items, words) = (model.items.clone(), model.waiting_words.clone());
    model.items.extend(items);
    model.waiting_words.extend(words);
    assert!(model.items.len() > 16);
    let out = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    let first = mark(&out.ui);
    state.scroll = 1;
    let out = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    let second = mark(&out.ui);
    assert_eq!((first.len(), second.len()), (1, 1));
    assert!(second[0].y > first[0].y, "the thumb follows the rows");
}

/// WP11.17i: the progress bar lies under the picture's well, never over it, so it cannot cover the
/// role glyph in the picture's lower left corner; the strip is between the two.
#[test]
fn the_progress_bar_never_covers_the_picture() {
    for size in [(1280, 720), (1920, 1080), (2560, 1440)] {
        for scale in [0.75f32, 1.0, 1.5, 2.0] {
            let l = sidebar_layout::layout(
                Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32),
                scale,
                4.0,
                true,
            );
            for n in 0..l.visible_slots() {
                let tile = l.slot(n);
                let (well, strip, bar) = (
                    picture_rect(&l, tile),
                    strip_rect(&l, tile),
                    bar_rect(&l, tile),
                );
                assert!(
                    bar.y >= well.bottom(),
                    "{size:?} x{scale}: bar {bar:?} over well {well:?}"
                );
                assert!(
                    strip.y >= well.bottom() && strip.bottom() <= bar.y + 0.5,
                    "{size:?} x{scale}"
                );
                assert_eq!(bar.bottom(), tile.bottom());
            }
        }
    }
}

/// N3 of the second review: the credits and the power reading stay in the resources plate and clear of
/// each other at every offered UI scale, with large numbers, and the low power sign beside them.
#[test]
fn the_resources_plate_holds_its_texts_at_every_offered_scale() {
    let f = fixture();
    for size in [(1280u32, 720u32), (1536, 864), (1920, 1080)] {
        for &scale in &crate::menu_look::MenuLook::embedded().ui_scales {
            for used in [9_000, 12_000] {
                let mut model = f.model(&f.situation(Some(123_456)), Tab::Structures);
                model.power = Some(PowerReading { made: 10_000, used });
                let mut ui = Ui::new(UiConfig {
                    scale,
                    ..UiConfig::default()
                });
                ui.record_texts();
                let input = at(10.0, 10.0);
                ui.begin_frame(input, size, 1.0);
                let _ = frame(
                    &mut ui,
                    &input,
                    &mut SidebarState::default(),
                    &model,
                    &f.setup(),
                );
                let l = sidebar_layout::layout(ui.screen(), ui.scale(), 4.0, true);
                let texts: Vec<(&str, Rect)> = ui
                    .texts()
                    .filter(|(_, b)| l.resources.contains(b.x, b.y))
                    .collect();
                let what = format!("{size:?} x{scale}, {used} used: {texts:?}");
                assert_eq!(texts.len(), 2, "{what}");
                let whole = format!("{}: {used}/10000", f.look.words.power);
                assert!(texts.iter().any(|(t, _)| t.contains("123456")), "{what}");
                assert!(texts.iter().any(|(t, _)| *t == whole), "{what}");
                assert!(!meets(texts[0].1, texts[1].1), "{what}");
                for (_, b) in &texts {
                    assert!(
                        b.right() <= l.resources.right() && b.bottom() <= l.resources.bottom(),
                        "{what} leaves {:?}",
                        l.resources
                    );
                }
                let (_, power) = texts.iter().find(|(t, _)| *t == whole).unwrap();
                let sign = if used > 10_000 {
                    sign_side(&f.look, l.scale)
                } else {
                    0.0
                };
                assert!(power.x >= l.power.x + sign, "{what}");
            }
        }
    }
}

/// S4 of the second review: the tooltip stands centred over the tile it is about, and is kept between
/// the deck's edges for the outer columns; the second row and a scrolled tab count from their own tile.
#[test]
fn the_tooltip_stands_over_its_tile() {
    let f = fixture();
    let mut model = f.model(&f.situation(Some(1000)), Tab::Structures);
    let (items, words) = (model.items.clone(), model.waiting_words.clone());
    for _ in 0..3 {
        model.items.extend(items.clone());
        model.waiting_words.extend(words.clone());
    }
    let mut clamped = 0;
    for size in [(1280, 720), (1920, 1080)] {
        let l = lay(&f, size);
        for scroll in [0, 1] {
            for n in 0..l.visible_slots() {
                let tile = l.slot(n);
                let mut state = SidebarState {
                    scroll,
                    ..SidebarState::default()
                };
                let mut ui = Ui::new(UiConfig::default());
                ui.record_texts();
                let input = at(tile.center().0, tile.center().1);
                ui.begin_frame(input, size, 1.0);
                let _ = frame(&mut ui, &input, &mut state, &model, &f.setup());
                let i = scroll * l.columns + n;
                let lines =
                    tooltip_lines(&model.items[i], model.waiting_words[i].as_deref(), &f.look);
                let (_, name) = ui
                    .texts()
                    .find(|(t, b)| {
                        *t == lines[0].0 && b.bottom() < l.deck.y && b.x > l.deck.x - 9.0
                    })
                    .unwrap_or_else(|| panic!("tile {n} at {size:?}"));
                let pad = (f32::from(f.look.text_pad_px) * l.scale * 2.0).round();
                let w = tooltip_rect(&ui, &l, tile, &f.look, &lines).w;
                let free = tile.center().0 - w * 0.5;
                let want = free.clamp(l.deck.x, l.deck.right() - w);
                assert!(
                    (name.x - pad - want).abs() <= 1.0,
                    "tile {n} at {size:?}, scroll {scroll}: {} for {want}",
                    name.x - pad
                );
                clamped += usize::from(free > l.deck.right() - w);
            }
        }
    }
    // (The rail plates left of the grid leave the first column its room.)
    assert!(clamped > 0);
}
