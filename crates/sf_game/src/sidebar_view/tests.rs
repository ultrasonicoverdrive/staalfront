use super::*;
use crate::sidebar::{Catalog, OwnFactory, Situation, Waiting, model as build_model};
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
    // With nothing queued a right press sends no command (the game says "nothing to cancel", WP11.2e) and keeps
    // the click from the map.
    let out = run(
        &f,
        &mut state,
        &model,
        press(at(x, y), MouseButton::Right),
        SIZE,
    );
    assert_eq!(out.actions, [Action::NothingToCancel]);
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
    let mut model = f.model(&f.situation(Some(1000)), Tab::Structures);
    model.items.truncate(8);
    model.waiting_words.truncate(8);
    let l = lay(&f, SIZE);
    let mut state = SidebarState::default();
    for (x, y) in [
        // Between the tab row and the tiles, and between two buttons of the rail.
        (l.slot(1).center().0, l.slot(1).y - 2.0),
        (l.tools[0].center().0, l.tools[0].bottom() + 2.0),
        // Between two tiles, and a place without an item.
        (l.slot(0).right() + l.gap.0 * 0.5, l.slot(0).center().1),
        l.slot(8).center(),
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
    // The deck shows 2 rows of 5; a list of 20 (the structures twice over) scrolls by a row.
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
    // Slot 0 is now the sixth item (one row of 5 on).
    let (x, y) = l.slot(0).center();
    let out = run(
        &f,
        &mut state,
        &model,
        press(at(x, y), MouseButton::Left),
        size,
    );
    assert_eq!(out.actions, [Action::ChooseStructure(model.items[5].kind)]);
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

/// The texts of a frame of the deck, with their places.
fn texts_of(f: &Fixture, model: &SidebarModel, size: (u32, u32), scale: f32) -> (Ui, Layout) {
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
        model,
        &f.setup(),
    );
    let l = sidebar_layout::layout(ui.screen(), ui.scale(), 4.0, true);
    (ui, l)
}

/// The ink the text in `at` is written in (a text without a dark ground of its own has its shadow under it).
fn inks_in(ui: &Ui, at: Rect) -> Vec<[u8; 4]> {
    let shade = arr(material().ink.shade);
    let mut inks: Vec<[u8; 4]> = ui
        .draw_list()
        .vertices
        .chunks_exact(4)
        .filter(|q| at.contains(q[0].pos[0], q[0].pos[1]) && q[0].mode[0] == 0)
        .map(|q| q[0].color)
        .filter(|c| *c != shade)
        .collect();
    inks.sort_unstable();
    inks.dedup();
    inks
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
fn the_progress_bar_is_as_long_as_the_progress_and_changes_with_the_state() {
    let f = fixture();
    let m = material();
    let mut model = f.model(&f.situation(Some(100_000)), Tab::Structures);
    // Item 0 is 40 % along at full speed, item 1 is 75 % along in a shortage of power, item 2 is 50 %
    // along and waits for credits.
    model.items[0].progress = Some(400);
    model.items[1].progress = Some(750);
    model.items[1].low_power = true;
    model.waiting_words[1] = Some("low power".to_owned());
    model.items[2].progress = Some(500);
    model.items[2].waiting = Some(Waiting::Credits);
    model.waiting_words[2] = Some("no credits".to_owned());
    let l = lay(&f, SIZE);
    let out = run(
        &f,
        &mut SidebarState::default(),
        &model,
        at(10.0, 10.0),
        SIZE,
    );
    let fills = |look| -> Vec<Rect> {
        let mut all = out.ui.boxes_of(look);
        all.retain(|r| l.deck.contains(r.x, r.y));
        all
    };
    for (n, look, share) in [
        (0, &m.bar_good, 0.4),
        (1, &m.bar_mid, 0.75),
        (2, &m.bar_low, 0.5),
    ] {
        let bed = bar_rect(&l, l.slot(n));
        let [got] = fills(look)[..] else {
            panic!("one bar for item {n}: {:?}", fills(look));
        };
        assert_eq!((got.x, got.y, got.h), (bed.x, bed.y, bed.h), "item {n}");
        assert!((got.w - bed.w * share).abs() <= 0.5, "item {n}: {got:?}");
        assert!(l.slot(n).contains(got.x, got.y) && got.bottom() < l.slot(n).bottom());
    }
    // Items without progress have no bar.
    assert_eq!(out.ui.boxes_of(&m.tile_bar_bed).len(), 3);
    // The colour does not stand alone: a wedge of four steps for the slow one, struck coins for the one
    // that waits for credits, nothing at full speed; and the bar of the one that waits is broken into dashes.
    let signs_in = |n: usize, ink: Color| {
        let s = l.slot(n);
        let mut all = quads_in(&out.ui, arr(ink));
        all.retain(|q| s.contains(q.x, q.y));
        all
    };
    let side = sign_side(&f.look, l.scale);
    let is_sign = |n: usize, sign: StateSign, ink: Color| {
        let got = signs_in(n, ink);
        let at = |q: &Rect| sign.parts(Rect::new(q.x, q.y, side, side));
        got.iter().any(|q| at(q).iter().all(|w| got.contains(w)))
    };
    let (amber, rust) = (m.ink.amber, m.ink.rust);
    assert!(signs_in(0, amber).is_empty() && signs_in(0, rust).is_empty());
    assert!(
        is_sign(1, StateSign::Slow, amber),
        "{:?}",
        signs_in(1, amber)
    );
    assert!(
        !is_sign(2, StateSign::Waits, rust) && struck_coins(&out.ui, l.slot(2)) == 1,
        "{:?}",
        signs_in(2, rust)
    );
    let lines = tooltip_lines(&model.items[1], model.waiting_words[1].as_deref(), &f.look);
    assert_eq!(lines.last(), Some(&("Low power".to_owned(), true)));
    let lines = tooltip_lines(&model.items[2], model.waiting_words[2].as_deref(), &f.look);
    assert_eq!(lines.last(), Some(&("No credits".to_owned(), true)));
}

#[test]
fn the_chosen_structure_gets_a_ring_and_the_others_do_not() {
    let f = fixture();
    let sit = f.situation(Some(1000));
    let mut model = f.model(&sit, Tab::Structures);
    let ring = &material().tile_chosen;
    let mut state = SidebarState::default();
    let plain = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    assert!(plain.ui.boxes_of(ring).is_empty());
    model.chosen = Some(model.items[2].kind);
    let chosen = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    assert_eq!(chosen.ui.boxes_of(ring), [lay(&f, SIZE).slot(2)]);
}

/// The tab row: the shown tab has the light and the gold foot, the others not.
#[test]
fn the_shown_tab_has_the_light_and_the_gold_foot() {
    let f = fixture();
    let m = material();
    let model = f.model(&f.situation(Some(1234)), Tab::Structures);
    let mut state = SidebarState::default();
    let l = lay(&f, SIZE);
    let out = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    assert_eq!(out.ui.boxes_of(&m.tab_on), [l.tabs[0]]);
    let foot = f32::from(m.foot_px);
    let t = l.tabs[0];
    assert_eq!(
        out.ui.boxes_of(&m.foot),
        [Rect::new(
            t.x + 1.0,
            t.bottom() - 1.0 - foot,
            t.w - 2.0,
            foot
        )]
    );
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
    assert!(empty.ui.boxes_of(&material().tile).is_empty());
    assert!(!busy.ui.boxes_of(&material().tile).is_empty());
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
    let m = material();
    let base = f.model(&f.situation(Some(1000)), Tab::Structures);
    let l = lay(&f, SIZE);
    let mut state = SidebarState::default();
    let mut looks = |tools: Option<ToolMode>| {
        let model = base.clone().with_tools(tools);
        let out = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
        // A button that is on has the gold foot too, inside its line.
        let mut feet = out.ui.boxes_of(&m.foot);
        feet.retain(|r| !l.tabs[0].contains(r.x, r.y));
        (
            out.ui.boxes_of(&m.button),
            out.ui.boxes_of(&m.button_on),
            out.ui.boxes_of(&m.button_dead),
            feet.len(),
        )
    };
    // No mode: both at rest. The loop button is dead on a tab without a factory.
    assert_eq!(looks(None), (l.tools.to_vec(), vec![], vec![l.repeat], 0));
    let sell = looks(Some(ToolMode::Sell));
    assert_eq!(
        sell,
        (vec![l.tools[0]], vec![l.tools[1]], vec![l.repeat], 1)
    );
    let repair = looks(Some(ToolMode::Repair));
    assert_eq!(
        repair,
        (vec![l.tools[1]], vec![l.tools[0]], vec![l.repeat], 1)
    );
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
    let m = material();
    let l = lay(&f, SIZE);
    let mut state = SidebarState::default();
    let mut model = f.model(&f.situation(Some(1000)), Tab::Infantry);
    let out = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    assert!(out.ui.boxes_of(&m.button_on).is_empty());
    assert!(out.ui.boxes_of(&m.button).contains(&l.repeat));
    model.repeat = Some(crate::sidebar::RepeatButton {
        factory: BARRACKS_SLOT,
        on: true,
    });
    let out = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    assert_eq!(out.ui.boxes_of(&m.button_on), [l.repeat]);
}

/// The chip in the top left corner of a tile: the count, with the loop sign as a word before it while
/// the factory repeats. The top right corner is the price's.
#[test]
fn an_item_of_a_repeating_factory_wears_the_loop_sign() {
    let f = fixture();
    let mut model = f.model(&f.situation(Some(1000)), Tab::Infantry);
    assert!(model.items.len() >= 3);
    model.items[0].repeating = true;
    model.items[0].count = 3;
    model.items[1].count = 2;
    let (ui, l) = texts_of(&f, &model, SIZE, 1.0);
    let chips = ui.boxes_of(&material().chip);
    assert_eq!(chips.len(), 2);
    for (n, chip) in chips.iter().enumerate() {
        let slot = l.slot(n);
        assert!(chip.x > slot.x && chip.x < slot.x + slot.w * 0.1);
        assert!(chip.right() < slot.right() && chip.y > slot.y);
        assert!(chip.bottom() < bar_rect(&l, slot).y);
    }
    let in_chip = |n: usize| -> Vec<&str> {
        ui.texts()
            .filter(|(_, b)| chips[n].contains(b.x, b.y))
            .map(|(t, _)| t)
            .collect()
    };
    assert_eq!(in_chip(0), [f.look.words.repeating.as_str(), "3"]);
    assert_eq!(in_chip(1), ["2"]);
}

fn meets(a: Rect, b: Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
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
            assert!(smallest >= 11.99, "{tab:?} at {scale}: {smallest} px");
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
                // The credits are figures in text now, and stand on their own mount above the deck: not
                // a text of the column (their own test is `hud_mounts::tests::the_credits_stand_in_their_display_at_every_offered_scale`).
                model.credits = None;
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
                    crate::sidebar_pictures::PictureSet::load(&assets(), &mut ui).unwrap()
                });
                let pictures = set.as_ref().map(|set| Pictures {
                    set,
                    faction: Faction::Meridian,
                    tint: Color(134, 52, 44, 255),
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
                let boxes: Vec<Rect> = ui.text_boxes().to_vec();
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
                // A line of text is 1.2 times its size high: the tenth above and below holds no ink.
                let ink = |b: &Rect| Rect::new(b.x, b.y + b.h * 0.1, b.w, b.h * 0.8);
                let boxes: Vec<Rect> = boxes.iter().map(ink).collect();
                for (i, a) in boxes.iter().enumerate() {
                    for b in &boxes[i + 1..] {
                        assert!(!meets(*a, *b), "{what}: {a:?} meets {b:?}");
                    }
                }
            }
        }
    }
}

pub(crate) fn assets() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

/// The luminance of the lightest patch of 6 x 6 texels of all pictures in `ui`, about as large as a letter on a tile,
/// in the part `(x0, y0, x1, y1)` of each (0 to 1).
pub(crate) fn lightest_patch(ui: &Ui, (x0, y0, x1, y1): (f32, f32, f32, f32)) -> f32 {
    use sf_ui::theme::luminance_srgb;
    let (w, h) = ui.pictures().size();
    let (w, h) = (w as usize, h as usize);
    let of = |v: f32, n: usize| (v * n as f32) as usize;
    let mut most: f32 = 0.0;
    for layer in 0..ui.pictures().len() {
        let texels = ui.pictures().layer(layer).unwrap();
        let at = |x: usize, y: usize| {
            let p = &texels[(y * w + x) * 4..][..4];
            luminance_srgb(Color(p[0], p[1], p[2], 255))
        };
        for y in (of(y0, h)..of(y1, h) - 5).step_by(6) {
            for x in (of(x0, w)..of(x1, w) - 5).step_by(6) {
                let patch: f32 = (0..36).map(|i| at(x + i % 6, y + i / 6)).sum();
                most = most.max(patch / 36.0);
            }
        }
    }
    assert!(most > 0.2, "a picture has a light place: {most}");
    most
}

/// The luminance of `light` under the thinnest stop of `plate`.
pub(crate) fn light_under(plate: &sf_ui::BoxLook, light: f32) -> f32 {
    use sf_ui::theme::luminance_srgb;
    let veil = plate.paint.iter().map(|p| p.1).min_by_key(|c| c.3).unwrap();
    let a = f32::from(veil.3) / 255.0;
    luminance_srgb(Color(veil.0, veil.1, veil.2, 255)) * a + light * (1.0 - a)
}

/// The lightest picture still carries the name, the price, the count and the percent: under them the strip,
/// the ground of the price and the chip leave the inks 4.5 : 1. The lightness of a picture is that of its
/// lightest patch of 6 x 6 texels, about as large as a letter on a tile, in the quarter the text stands in;
/// a glint of one texel is smaller than a stroke. (The inks on the plates: `hud_material`.)
#[test]
fn the_figures_read_on_the_lightest_picture() {
    use sf_ui::theme::{contrast_x100, luminance_srgb};
    let m = material();
    let mut ui = Ui::new(UiConfig::default());
    let set = crate::sidebar_pictures::PictureSet::load(&assets(), &mut ui).unwrap();
    assert_eq!(set.len(), 47);
    let lightest = |right: bool, lower: bool| {
        let at = |far: bool| if far { (0.5, 1.0) } else { (0.0, 0.5) };
        let ((x0, x1), (y0, y1)) = (at(right), at(lower));
        lightest_patch(&ui, (x0, y0, x1, y1))
    };
    let under = light_under;
    let strip = under(
        &m.tile_strip,
        lightest(false, true).max(lightest(true, true)),
    );
    let price = under(&m.tile_price, lightest(true, false));
    let count = under(&m.chip, lightest(false, false));
    // The state stands on a tile that is being built.
    // (With no more than the light of the edge over it, where it is done.)
    let hand = m.tile_sweep.hand;
    let glow = f32::from(hand.3) / 255.0;
    let lit = lightest(true, true);
    let state = under(&m.chip, lit + (luminance_srgb(hand) - lit) * glow);
    let ink = m.ink;
    let got = [
        ("name", ink.bone, strip),
        ("price", ink.price, price),
        ("price that cannot be paid", ink.rust, price),
        ("count", ink.figure, count),
        ("percent in low power", ink.amber, state),
        ("why it waits", ink.rust, state),
    ]
    .map(|(what, ink, ground)| (what, contrast_x100(luminance_srgb(ink), ground)));
    assert!(got.iter().all(|(_, c)| *c >= 450), "{got:?}");
}

/// The labels of the tabs and the rail stand whole on their plates at every offered UI scale.
#[test]
fn the_tab_and_rail_labels_fit() {
    let f = fixture();
    let model = f.model(&f.situation(Some(1000)), Tab::Structures);
    for size in [(1280, 720), (1920, 1080)] {
        for &scale in &crate::menu_look::MenuLook::embedded().ui_scales {
            let (ui, l) = texts_of(&f, &model, size, scale);
            for (label, rect) in [
                (&f.look.tab_labels.0, l.tabs[0]),
                (&f.look.tab_labels.1, l.tabs[1]),
                (&f.look.tab_labels.2, l.tabs[2]),
                (&f.look.tab_labels.3, l.tabs[3]),
                (&f.look.tool_labels.0, l.tools[0]),
                (&f.look.tool_labels.1, l.tools[1]),
                (&f.look.words.repeat, l.repeat),
            ] {
                let found = ui.texts().any(|(t, b)| {
                    t == label
                        && b.x >= rect.x
                        && b.right() <= rect.right()
                        && rect.contains(b.x, b.y)
                });
                assert!(found, "{label} at {size:?} x{scale}");
            }
        }
    }
}

/// S1 of the first review of WP11.17i: normal progress, low power and waiting do not differ by hue alone:
/// each sign is a shape of its own, and the bar of the one that waits is broken.
#[test]
fn the_signs_differ_in_shape() {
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
    // A padlock: a body with a bow over it that is open in the middle.
    let lock = StateSign::Locked.parts(Rect::new(10.0, 20.0, 12.0, 12.0));
    let covers = |x: f32, y: f32| lock.iter().any(|r| r.contains(x, y));
    assert!(covers(16.5, 28.5) && covers(16.5, 21.0) && covers(14.0, 23.5) && covers(18.0, 23.5));
    assert!(!covers(16.5, 23.5) && !covers(11.5, 21.0), "{lock:?}");
    // The one without credits has a sign of the atlas, the struck coins.
    assert!(StateSign::Broke.parts(at).is_empty());
}

/// How many struck coins are drawn in `at`.
fn struck_coins(ui: &Ui, at: Rect) -> usize {
    let quads = ui.draw_list().vertices.chunks_exact(4);
    // A sign is one square quad of the atlas; no other thing in rust on a tile is one, for the digits are higher
    // than wide and the other signs are filled with the one white texel.
    let square = |q: &&[sf_ui::draw::Vertex]| {
        let (w, h) = (q[2].pos[0] - q[0].pos[0], q[2].pos[1] - q[0].pos[1]);
        q[0].mode[0] == 0 && w == h && w >= 6.0 && q[0].uv != q[2].uv
    };
    quads
        .filter(square)
        .filter(|q| at.contains(q[0].pos[0], q[0].pos[1]) && q[0].color == arr(material().ink.rust))
        .count()
}

/// Each reason to stand still has its own sign, and a queued one that has not begun has none.
#[test]
fn every_state_has_its_own_sign() {
    let f = fixture();
    let mut item = f.model(&f.situation(Some(1000)), Tab::Structures).items[0].clone();
    let mut of = |waiting: Option<Waiting>, low_power: bool| {
        (item.waiting, item.low_power) = (waiting, low_power);
        StateSign::of(&item)
    };
    assert_eq!(of(None, false), None);
    assert_eq!(of(None, true), Some(StateSign::Slow));
    assert_eq!(of(Some(Waiting::Credits), true), Some(StateSign::Broke));
    let needs = Waiting::Needs(f.kind("radar"));
    assert_eq!(of(Some(needs), false), Some(StateSign::Locked));
    assert_eq!(of(Some(Waiting::Exit), false), Some(StateSign::Waits));
    assert_eq!(of(Some(Waiting::Stopped), false), Some(StateSign::Waits));
}

/// What a sweep quad says: its place, how far it has turned, its veil and its glow.
fn sweeps(ui: &Ui) -> Vec<(usize, Rect, f32, [u8; 4], u32)> {
    let list = ui.draw_list();
    let quads = list.vertices.chunks_exact(4).enumerate();
    quads
        .filter(|(_, q)| q[0].mode[0] == 5)
        .map(|(i, q)| {
            let m = q[0].mode;
            let b = &list.boxes[usize::from(m[1]) | usize::from(m[2]) << 8];
            (i, b.rect(), b.shape[0], q[0].color, b.c_edge[0])
        })
        .collect()
}

/// WP11.17m-4: the veil lies over the whole picture of a tile that is being built, as far turned as it is along,
/// whole over one that waits its turn, and not on the others; it lies over the picture and under every text of
/// its tile, so the percent is never veiled. One that stands still has the other glow.
#[test]
fn the_veil_covers_what_is_still_to_be_built_and_no_text() {
    let f = fixture();
    let m = material();
    let mut model = f.model(&f.situation(Some(100_000)), Tab::Structures);
    model.items[0].progress = Some(400);
    model.items[1].progress = Some(750);
    model.items[1].waiting = Some(Waiting::Exit);
    model.waiting_words[1] = Some("exit blocked".into());
    model.items[2].count = 2;
    let (ui, l) = texts_of(&f, &model, SIZE, 1.0);
    let got = sweeps(&ui);
    assert_eq!(got.len(), 3);
    let light = |c: Color| u32::from_le_bytes(c.to_array());
    for ((n, turned, glow), (quad, at, done, veil, hand)) in [
        (0, 0.4, m.tile_sweep.hand),
        (1, 0.75, m.tile_sweep.held),
        (2, 0.0, m.tile_sweep.hand),
    ]
    .into_iter()
    .zip(got)
    {
        assert_eq!(at, l.slot(n).inset(1.0), "tile {n}");
        assert_eq!((done, veil), (turned, arr(m.tile_sweep.veil)), "tile {n}");
        if turned > 0.0 {
            assert_eq!(hand, light(glow), "tile {n}");
        }
        // Every letter of the tile comes later in the list.
        let quads = ui.draw_list().vertices.chunks_exact(4).enumerate();
        let mut letters = quads.filter(|(_, q)| {
            let ink = [
                m.ink.figure,
                m.ink.rust,
                m.ink.gold,
                m.ink.price,
                m.ink.bone,
            ]
            .map(arr);
            q[0].mode[0] == 0 && ink.contains(&q[0].color) && at.contains(q[0].pos[0], q[0].pos[1])
        });
        assert!(letters.all(|(i, _)| i > quad), "tile {n}");
    }
    let percent = ui.texts().find(|(t, _)| *t == "40%").expect("the percent");
    assert!(l.slot(0).contains(percent.1.x, percent.1.y));
}

/// The veil takes 48 % of the light, and under it every picture is still a picture: its light and its dark
/// parts are at least 1.5 : 1 apart (as the shader lays it: in sRGB levels).
#[test]
fn a_picture_under_the_veil_is_recognisable() {
    use sf_ui::theme::{contrast_x100, luminance_srgb};
    let veil = material().tile_sweep.veil;
    assert_eq!(veil.3, 122, "48 % of 255");
    let mut ui = Ui::new(UiConfig::default());
    let set = crate::sidebar_pictures::PictureSet::load(&assets(), &mut ui).unwrap();
    let a = f32::from(veil.3) / 255.0;
    let under = |v: u8, by: u8| (f32::from(v) * (1.0 - a) + f32::from(by) * a).round() as u8;
    let mut lowest = u32::MAX;
    for layer in 0..set.len() {
        let texels = ui.pictures().layer(layer).unwrap().chunks_exact(4);
        let mut light: Vec<f32> = texels
            .map(|p| {
                let c =
                    [(p[0], veil.0), (p[1], veil.1), (p[2], veil.2)].map(|(v, by)| under(v, by));
                luminance_srgb(Color(c[0], c[1], c[2], 255))
            })
            .collect();
        light.sort_by(f32::total_cmp);
        let at = |pct: usize| light[light.len() * pct / 100];
        lowest = lowest.min(contrast_x100(at(95), at(20)));
    }
    println!("the flattest picture under the veil: {lowest} hundredths");
    assert!(lowest >= 150, "{lowest}");
}

/// The three bars differ in lightness too, in one order: at full speed the lightest, standing still the darkest,
/// each at least 1.2 : 1 from the next.
#[test]
fn the_bars_differ_in_lightness() {
    use sf_ui::theme::{contrast_x100, luminance_srgb};
    let m = material();
    let light = |b: &sf_ui::BoxLook| {
        let sum: f32 = b.paint.iter().map(|(_, c)| luminance_srgb(*c)).sum();
        sum / 4.0
    };
    let [good, mid, low] = [&m.bar_good, &m.bar_mid, &m.bar_low].map(light);
    assert!(good > mid && mid > low, "{good} {mid} {low}");
    let steps = [contrast_x100(good, mid), contrast_x100(mid, low)];
    assert!(steps.iter().all(|s| *s >= 120), "{steps:?}");
}

/// The chosen structure says "Place" at the left over its strip, unless it is being built already: then the tile
/// says how far it is.
#[test]
fn the_chosen_structure_says_place() {
    let f = fixture();
    let m = material();
    for (size, scale) in [((1920, 1080), 1.0), ((1366, 768), 1.0), ((1920, 1080), 2.0)] {
        let mut model = f.model(&f.situation(Some(1000)), Tab::Structures);
        model.chosen = Some(model.items[2].kind);
        let (ui, l) = texts_of(&f, &model, size, scale);
        let [plate] = ui.boxes_of(&m.tile_place)[..] else {
            panic!("one plate at {size:?}");
        };
        let tile = l.slot(2);
        assert!(tile.contains(plate.x, plate.y) && plate.right() < tile.right());
        assert!(plate.bottom() <= bar_rect(&l, tile).y);
        let word = ui.texts().find(|(t, _)| *t == f.look.words.place);
        let (_, at) = word.expect("the word");
        assert!(at.x >= plate.x && at.right() <= plate.right());
        model.items[2].progress = Some(100);
        let (ui, _) = texts_of(&f, &model, size, scale);
        assert!(ui.boxes_of(&m.tile_place).is_empty());
    }
}

/// An item that cannot be paid has the struck coins at every pinned size, beside the count and the loop sign
/// too, for every item of both sides.
#[test]
fn what_cannot_be_paid_always_has_the_struck_coins() {
    let f = fixture();
    let sit = f.situation(Some(0));
    for (size, scale) in [((1920, 1080), 1.0), ((1366, 768), 1.0), ((1920, 1080), 2.0)] {
        for faction in [Faction::Meridian, Faction::Veyran] {
            let catalog = Catalog::build(&f.defs, faction, &f.look, sf_sim::BuildSpeed::FULL);
            for tab in Tab::ALL {
                let mut model = build_model(&catalog, &sit, tab, None, None, &f.look);
                for item in &mut model.items {
                    assert!(!item.affordable);
                    item.count = 2;
                    // Only a factory repeats.
                    item.repeating = tab != Tab::Structures;
                }
                let (ui, l) = texts_of(&f, &model, size, scale);
                for (n, item) in model.items.iter().enumerate().take(l.visible_slots()) {
                    let coins = struck_coins(&ui, l.slot(n));
                    assert_eq!(
                        coins, 1,
                        "{} ({}) at {size:?} x{scale}",
                        item.name, item.cost
                    );
                }
            }
        }
    }
}

/// The price stands in the upper right corner of its tile, in the ink of a price; more than the credits, it is in rust
/// with struck coins before it, so the colour does not stand alone.
#[test]
fn the_price_stands_at_the_top_right_and_says_whether_it_can_be_paid() {
    let f = fixture();
    let m = material();
    let model = f.model(&f.situation(Some(500)), Tab::Structures);
    let (ui, l) = texts_of(&f, &model, SIZE, 1.0);
    let grounds = ui.boxes_of(&m.tile_price);
    let (mut paid, mut unpaid) = (0, 0);
    for (n, item) in model.items.iter().enumerate().take(l.visible_slots()) {
        let tile = l.slot(n);
        let ground = grounds[n];
        assert_eq!(
            (ground.right(), ground.y),
            (tile.right() - 1.0, tile.y + 1.0)
        );
        let price = item.cost.to_string();
        let (_, at) = ui
            .texts()
            .find(|(t, b)| *t == price && ground.contains(b.x, b.y))
            .unwrap_or_else(|| panic!("the price of slot {n}"));
        assert!(at.right() <= ground.right() && at.bottom() <= ground.bottom() + 1.0);
        assert!(ground.bottom() < bar_rect(&l, tile).y);
        let ink = if item.cost <= 500 {
            paid += 1;
            m.ink.price
        } else {
            unpaid += 1;
            m.ink.rust
        };
        let grown = Rect::new(at.x - 1.0, at.y, at.w + 2.0, at.h);
        assert_eq!(inks_in(&ui, grown), [arr(ink)], "slot {n}");
        let coins = quads_in(&ui, arr(m.ink.rust));
        let struck = coins
            .iter()
            .any(|q| ground.contains(q.x, q.y) && q.right() <= at.x);
        assert_eq!(struck, item.cost > 500, "slot {n}");
    }
    assert!(paid > 0 && unpaid > 0);
}

/// WP11.17m-2: every name of the build list stands whole in the strip of its tile, in full or in the short
/// form of `sidebar.ron`, never cut: both factions, all tabs, at the two pinned sizes and at UI scale 2.
#[test]
fn every_name_stands_whole_in_its_strip() {
    let f = fixture();
    let sit = f.situation(Some(100_000));
    for (size, scale) in [((1920, 1080), 1.0), ((1366, 768), 1.0), ((1920, 1080), 2.0)] {
        let mut seen = 0;
        for faction in [Faction::Meridian, Faction::Veyran] {
            let catalog = Catalog::build(&f.defs, faction, &f.look, sf_sim::BuildSpeed::FULL);
            for tab in Tab::ALL {
                let model = build_model(&catalog, &sit, tab, None, None, &f.look);
                // Every kind of the tab, whether this world could build it or not.
                for entry in catalog.entries().iter().filter(|e| e.tab == tab) {
                    let mut one = model.clone();
                    let Some(mut item) = f.model(&sit, Tab::Structures).items.first().cloned()
                    else {
                        panic!("an item to copy");
                    };
                    (item.kind, item.name, item.cost) =
                        (entry.kind, entry.name.clone(), entry.cost);
                    // Every other one as the chosen structure, whose line stands round the strip.
                    one.chosen = (seen % 2 == 1).then_some(item.kind);
                    (one.items, one.waiting_words) = (vec![item], vec![None]);
                    let (ui, l) = texts_of(&f, &one, size, scale);
                    let strip = strip_rect(&l, l.slot(0));
                    let (whole, short) = (sentence(&entry.name), tile_name(&entry.name, &f.look));
                    let what = format!("{whole} at {size:?} x{scale}");
                    let (_, at) = ui
                        .texts()
                        .find(|(t, b)| {
                            (*t == whole || *t == short) && strip.contains(b.x, b.center().1)
                        })
                        .unwrap_or_else(|| panic!("{what} has no whole name"));
                    assert!(at.right() <= strip.right(), "{what}: {at:?} in {strip:?}");
                    seen += 1;
                }
            }
        }
        assert_eq!(seen, 47, "every picture of the manifest has a name");
    }
}

/// S4 of the first review: the mark is drawn for a list longer than the deck shows and only then.
#[test]
fn a_long_tab_draws_its_scroll_mark() {
    let f = fixture();
    let mut model = f.model(&f.situation(Some(1000)), Tab::Structures);
    let l = lay(&f, SIZE);
    let mark = |ui: &Ui| ui.boxes_of(&material().scroll_thumb);
    let mut state = SidebarState::default();
    assert!(model.items.len() <= l.visible_slots());
    let out = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    assert!(mark(&out.ui).is_empty());
    let (items, words) = (model.items.clone(), model.waiting_words.clone());
    model.items.extend(items);
    model.waiting_words.extend(words);
    assert!(model.items.len() > l.visible_slots());
    let out = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    let first = mark(&out.ui);
    state.scroll = 1;
    let out = run(&f, &mut state, &model, at(10.0, 10.0), SIZE);
    let second = mark(&out.ui);
    assert_eq!((first.len(), second.len()), (1, 1));
    assert!(first[0].x >= l.area.right() && first[0].right() <= l.deck.right());
    assert!(second[0].y > first[0].y, "the thumb follows the rows");
}

/// The parts of a tile at every offered scale: the strip along its lower edge, the progress bar on top of
/// it, inside the outer line.
#[test]
fn the_strip_and_the_bar_stand_in_their_tile() {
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
                let (strip, bar) = (strip_rect(&l, tile), bar_rect(&l, tile));
                let what = format!("{size:?} x{scale}, tile {n}");
                let line = scale.round().max(1.0);
                assert_eq!(strip.bottom(), tile.bottom() - line, "{what}");
                assert!(strip.h < tile.h * 0.4, "{what}");
                assert_eq!(bar.bottom(), strip.y, "{what}");
                assert!(bar.x > tile.x && bar.right() < tile.right(), "{what}");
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
                let pad = (f32::from(f.look.tip_pad_px) * l.scale).round();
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
