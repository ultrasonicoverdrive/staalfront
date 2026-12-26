use sf_ui::UiConfig;

use super::*;
use crate::map_list::{broken_row, fake_row};
use crate::menu::{Event, Menu, Page, Screen};
use crate::settings::Settings;
use sf_engine::Bindings;

fn look() -> &'static MenuLook {
    MenuLook::embedded()
}

fn menu() -> Menu {
    Menu::new(Settings::default(), Bindings::builtin())
}

fn screen(w: u32, h: u32) -> Rect {
    Rect::new(0.0, 0.0, w as f32, h as f32)
}

/// Text width as the UI font might measure it, near enough for wrapping.
fn measure(scale: f32) -> impl Fn(&str) -> f32 {
    move |t: &str| t.chars().count() as f32 * 7.0 * scale
}

/// Every screen the menus can show.
fn screens() -> Vec<(&'static str, Menu)> {
    let mut out = Vec::new();
    let mut start = menu();
    start.open_start();
    out.push(("start", start));
    let mut pause = menu();
    pause.open_pause();
    out.push(("pause", pause));
    for (name, page) in [
        ("keys", Page::Keys),
        ("graphics", Page::Graphics),
        ("accessibility", Page::Accessibility),
        ("sound", Page::Sound),
    ] {
        let mut m = menu();
        m.open_settings(page);
        out.push((name, m));
    }
    out.push(("campaign", ten_missions()));
    out.push(("loading", loading(5, 700)));
    out.push(("mission won", mission_over(true)));
    out.push(("mission lost", mission_over(false)));
    out
}

/// The loading screen with `done` of its 9 parts done, at `ms` of the frames' clock.
fn loading(done: u8, ms: u64) -> Menu {
    let mut m = menu();
    m.open_loading();
    m.set_loading(done, 9, ms);
    m
}

/// The bar of the loading screen has a light part for every step that is done and no more, whatever the time, and its mark
/// moves over the next part only. "Reduce motion" holds it still. The bar, the centred line and the button stand under
/// each other.
#[test]
fn the_loading_bar_shows_the_steps_that_are_done() {
    let bar = &look().loading.bar;
    let draw = |m: &Menu| {
        let mut ui = Ui::new(UiConfig::default());
        let real = UiInput::default();
        begin_frame(&mut ui, real, (1920, 1080), 1.0, true);
        finish_frame(&mut ui, real, Some(m));
        ui
    };
    let ui = draw(&loading(0, 0));
    let model = loading(0, 0).model(fit(ui.screen(), 1.0, look())).unwrap();
    let lay = layout(&model, look(), ui.screen(), 1.0, &|t: &str| ui.measure(t).0);
    let (place, line) = (lay.progress.unwrap(), lay.notice.unwrap());
    assert!(lay.title.bottom() <= place.y && place.bottom() <= line.y);
    assert!(line.bottom() <= lay.buttons[0].y);
    let boxes = ui.text_boxes().iter();
    let on_the_line: Vec<_> = boxes
        .filter(|b| b.y >= line.y && b.bottom() <= line.bottom())
        .collect();
    let [text] = on_the_line[..] else {
        panic!("{on_the_line:?}");
    };
    let middle = |r: Rect| r.x + r.w * 0.5;
    assert!((middle(*text) - middle(lay.panel)).abs() <= 1.0, "{text:?}");
    let inner = place.inset(2.0);
    let part = inner.w / 9.0;
    for done in 0..=9_u8 {
        let mut marks = Vec::new();
        for ms in [0, 800, 1000] {
            let ui = draw(&loading(done, ms));
            assert_eq!(ui.boxes_of(&bar.bed), [place]);
            let light: f32 = ui.boxes_of(&bar.done).iter().map(|b| b.w).sum();
            let want = part * f32::from(done);
            assert!((light - want).abs() <= 1.0, "{done}: {light} of {want}");
            marks.extend(ui.boxes_of(&bar.mark));
        }
        if done == 9 {
            assert!(marks.is_empty(), "nothing is being made");
            continue;
        }
        assert_eq!(marks.len(), 3);
        assert!(marks[1].x > marks[2].x && marks[2].x > marks[0].x);
        for m in marks {
            assert!(m.x >= inner.x + part * f32::from(done) - 1.0);
            assert!(m.right() <= inner.x + part * f32::from(done + 1) + 1.0);
        }
    }
    let mut still = menu();
    let mut settings = still.settings().clone();
    settings.reduce_motion = true;
    still.set_settings(settings);
    still.open_loading();
    let mut at = |ms| {
        still.set_loading(8, 9, ms);
        draw(&still).boxes_of(&bar.mark)
    };
    assert_eq!(at(0), at(800));
}

/// The campaign screen with ten missions, all their texts as long as the campaign file lets them be.
fn ten_missions() -> Menu {
    use crate::campaign_list::{MissionState as S, fake_row};
    let mut m = menu();
    m.open_start();
    m.handle(Event::Click(Item::OpenCampaign));
    let rows = (1..=10)
        .map(|n| {
            fake_row(
                n,
                match n {
                    1..=3 => S::Done,
                    4 => S::Open,
                    5 => S::Broken,
                    6 | 7 => S::Locked,
                    _ => S::NotBuilt,
                },
            )
        })
        .collect();
    m.set_campaign("The Meridian Compact", rows, None);
    m
}

/// The result of a mission with a closing message of 145 characters and the line about a win that was not saved.
fn mission_over(won: bool) -> Menu {
    let mut m = menu();
    m.open_mission_result(crate::campaign_list::MissionEnd {
        title: "Ashes at First Light".into(),
        won,
        closing: Some("words of ".repeat(16) + "!"),
        time: "112:34".into(),
        own_losses: 1234,
        enemy_losses: 1234,
        next: None,
        unsaved: won,
    });
    m
}

fn inside(outer: Rect, r: Rect) -> bool {
    r.x >= outer.x - 0.5
        && r.y >= outer.y - 0.5
        && r.right() <= outer.right() + 0.5
        && r.bottom() <= outer.bottom() + 0.5
}

fn overlap(a: Rect, b: Rect) -> bool {
    a.x < b.right() - 0.5
        && b.x < a.right() - 0.5
        && a.y < b.bottom() - 0.5
        && b.y < a.bottom() - 0.5
}

/// Every control rectangle of a layout, with the item it carries.
fn controls(model: &Model, lay: &Layout) -> Vec<(Rect, Item)> {
    let mut out: Vec<(Rect, Item)> = Vec::new();
    out.extend(
        lay.buttons
            .iter()
            .zip(&model.buttons)
            .map(|(r, c)| (*r, c.item)),
    );
    out.extend(lay.tabs.iter().zip(&model.tabs).map(|(r, c)| (*r, c.item)));
    for (placed, row) in lay.rows.iter().zip(&model.rows) {
        if let Row::Setting { controls, .. } = row {
            out.extend(
                placed
                    .controls
                    .iter()
                    .zip(controls)
                    .filter(|(_, c)| !c.blank)
                    .map(|(r, c)| (*r, c.item)),
            );
        }
    }
    out.extend(
        lay.footer
            .iter()
            .zip(&model.footer)
            .map(|(r, c)| (*r, c.item)),
    );
    out
}

#[test]
fn the_key_list_gets_two_columns_when_the_window_is_wide_and_fewer_rows_when_it_is_short() {
    let l = look();
    let f = fit(screen(1280, 720), 1.0, l);
    assert_eq!(f.columns, 2);
    assert!(f.rows >= 10, "{f:?}");
    // The same window at scale 1.5: still readable, fewer rows.
    let big = fit(screen(1280, 720), 1.5, l);
    assert!(big.rows < f.rows && big.rows >= 3, "{big:?}");
    // A big window shows more rows than a small one.
    assert!(fit(screen(1920, 1080), 1.0, l).rows > f.rows);
    // At scale 2 the panel takes the width of a 1280-wide window: one column.
    assert_eq!(fit(screen(1280, 720), 2.0, l).columns, 1);
    // Never fewer than 3 rows, however small the window.
    assert_eq!(fit(screen(300, 200), 2.0, l).rows, 3);
}

#[test]
fn the_music_row_lines_up_with_the_other_volume_rows() {
    let l = look();
    let mut m = menu();
    m.open_settings(Page::Sound);
    let w = screen(1280, 720);
    let model = m.model(fit(w, 1.0, l)).unwrap();
    let lay = layout(&model, l, w, 1.0, &measure(1.0));
    let rects = |label: &str| -> Vec<Rect> {
        model
            .rows
            .iter()
            .zip(&lay.rows)
            .find_map(|(r, placed)| match r {
                Row::Setting { label: n, .. } if n == label => Some(placed.controls.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no row {label:?}"))
    };
    let master = rects("Master");
    let music = rects("Music");
    assert_eq!(master.len(), 4);
    for i in 0..3 {
        assert_eq!(
            (music[i].x, music[i].w),
            (master[i].x, master[i].w),
            "control {i} of the music row"
        );
    }
    // Nothing is hit on the blank place: a click there finds no item.
    let blank = music[3];
    assert_eq!(
        hit(
            &model,
            &lay,
            blank.x + blank.w * 0.5,
            blank.y + blank.h * 0.5
        ),
        None
    );
}

#[test]
fn every_screen_fits_the_window_at_every_scale_the_settings_offer() {
    let l = look();
    for (w, h) in [(1280u32, 720u32), (1920, 1080), (2560, 1440)] {
        for &scale in &l.ui_scales {
            // Scale 2 on a 720 p window is the one case that is allowed not to fit the height; the
            // width must still fit.
            let tall_enough = !(scale >= 2.0 && h < 1080);
            for (name, m) in screens() {
                let f = fit(screen(w, h), scale, l);
                let model = m.model(f).unwrap();
                let lay = layout(&model, l, screen(w, h), scale, &measure(scale));
                let win = screen(w, h);
                let what = format!("{name} at {w}x{h} scale {scale}");
                assert!(
                    lay.panel.x >= 0.0 && lay.panel.right() <= win.right(),
                    "{what}: width"
                );
                if tall_enough {
                    assert!(inside(win, lay.panel), "{what}: {:?}", lay.panel);
                }
                for (r, item) in controls(&model, &lay) {
                    assert!(
                        inside(lay.panel, r),
                        "{what}: {item:?} at {r:?} outside {:?}",
                        lay.panel
                    );
                    assert!(r.w >= 1.0 && r.h >= 1.0, "{what}: {item:?}");
                }
                // No two controls on top of each other.
                let all = controls(&model, &lay);
                for (i, (a, ia)) in all.iter().enumerate() {
                    for (b, ib) in &all[i + 1..] {
                        assert!(!overlap(*a, *b), "{what}: {ia:?} and {ib:?}");
                    }
                }
            }
        }
    }
}

/// WP9.4c: the start menu has nine buttons since WP12.8-6 (eight since WP13.2c, seven since WP13.3b-1, six before; about 800 px at UI scale 2). In a window lower than that the
/// buttons shrink so every one, Quit last, stays inside the window; where it fits nothing changes.
#[test]
fn the_start_menu_fits_a_low_window_at_every_scale() {
    let l = look();
    for (w, h) in [(1280u32, 720u32), (1024, 600), (800, 480)] {
        for &scale in &l.ui_scales {
            let mut m = menu();
            m.open_start();
            let win = screen(w, h);
            let model = m.model(fit(win, scale, l)).unwrap();
            let lay = layout(&model, l, win, scale, &measure(scale));
            assert_eq!(lay.buttons.len(), 9);
            for b in &lay.buttons {
                assert!(inside(win, *b), "{w}x{h} scale {scale}: {b:?}");
                assert!(inside(lay.panel, *b), "{w}x{h} scale {scale}: {b:?}");
            }
            for pair in lay.buttons.windows(2) {
                assert!(!overlap(pair[0], pair[1]), "{w}x{h} scale {scale}");
            }
        }
    }
    // Where it fits, the buttons keep their full height.
    let mut m = menu();
    m.open_start();
    let win = screen(1920, 1080);
    let lay = layout(
        &m.model(fit(win, 2.0, l)).unwrap(),
        l,
        win,
        2.0,
        &measure(2.0),
    );
    assert_eq!(lay.buttons[0].h, px(l.button.height_px, 2.0));
}

#[test]
fn the_panel_is_centred() {
    let l = look();
    let mut m = menu();
    m.open_pause();
    let w = screen(1280, 720);
    let model = m.model(fit(w, 1.0, l)).unwrap();
    let lay = layout(&model, l, w, 1.0, &measure(1.0));
    assert!((lay.panel.x + lay.panel.w * 0.5 - 640.0).abs() <= 1.0);
    assert!((lay.panel.y + lay.panel.h * 0.5 - 360.0).abs() <= 1.0);
}

#[test]
fn a_click_on_a_control_finds_its_item_and_the_blank_parts_find_none() {
    let l = look();
    let w = screen(1280, 720);
    for (name, m) in screens() {
        let model = m.model(fit(w, 1.0, l)).unwrap();
        let lay = layout(&model, l, w, 1.0, &measure(1.0));
        for (r, item) in controls(&model, &lay) {
            let (x, y) = r.center();
            assert_eq!(hit(&model, &lay, x, y), Some(item), "{name}");
        }
        assert_eq!(
            hit(&model, &lay, 2.0, 2.0),
            None,
            "{name}: outside the panel"
        );
        // The title strip is not a button.
        let (x, y) = lay.title.center();
        assert_eq!(hit(&model, &lay, x, y), None, "{name}: the title");
    }
}

#[test]
fn a_long_line_wraps_at_the_width_and_a_long_word_stays_whole() {
    let m = |t: &str| t.chars().count() as f32 * 10.0;
    assert_eq!(wrap("one two three", 1000.0, &m), ["one two three"]);
    assert_eq!(wrap("one two three", 80.0, &m), ["one two", "three"]);
    assert_eq!(wrap("one two three", 40.0, &m), ["one", "two", "three"]);
    assert_eq!(wrap("extraordinary x", 50.0, &m), ["extraordinary", "x"]);
    assert_eq!(wrap("", 50.0, &m), [""]);
    for line in wrap(&look().words.sound_ra_hint, 400.0, &m) {
        assert!(m(&line) <= 400.0, "{line:?}");
    }
}

/// One frame of the menu on a real `Ui`, the way the HUD does it: `begin_frame`, a game button
/// declared with the input that call returned, `finish_frame`.
struct Frame {
    ui: Ui,
    menu: Menu,
}

impl Frame {
    fn new(menu: Menu) -> Frame {
        Frame {
            ui: Ui::new(UiConfig::default()),
            menu,
        }
    }

    /// Returns the menu button that was clicked, whether the game's button reacted at all, and whether
    /// the UI has the pointer.
    fn run(&mut self, real: UiInput, game_button: Rect) -> (Option<Item>, bool, bool) {
        let open = self.menu.is_open();
        // The game's widgets are declared with the input `begin_frame` hands out.
        let game_input = begin_frame(&mut self.ui, real, (1280, 720), 1.0, open);
        assert_eq!(game_input, if open { UiInput::default() } else { real });
        let game = self.ui.button("game", game_button, "Game", true);
        let menu = open.then_some(&self.menu);
        let clicked = finish_frame(&mut self.ui, real, menu);
        (
            clicked,
            game.clicked || game.hovered || game.pressed,
            self.ui.pointer_over_ui(),
        )
    }
}

fn at(x: f32, y: f32) -> UiInput {
    UiInput {
        cursor: Some((x, y)),
        ..UiInput::default()
    }
}

fn pressed(mut i: UiInput) -> UiInput {
    i.down[0] = true;
    i.pressed[0] = true;
    i
}

fn released(mut i: UiInput) -> UiInput {
    i.released[0] = true;
    i
}

/// A press and a release on a button of the menu, through the same calls the HUD makes, are a click
/// on that button's item: the whole way from a pointer to an `Item`.
#[test]
fn a_press_and_release_on_a_button_gives_its_item() {
    let l = look();
    let w = screen(1280, 720);
    let mut m = menu();
    m.open_pause();
    let model = m.model(fit(w, 1.0, l)).unwrap();
    let lay = layout(&model, l, w, 1.0, &measure(1.0));
    let mut frame = Frame::new(m);
    // Something else at the same place in the game's UI: it must not answer.
    let game_button = lay.buttons[1];
    for (i, item) in [
        Item::Resume,
        Item::QuickSave,
        Item::OpenSaves,
        Item::Restart,
        Item::OpenSettings,
        Item::MainMenu,
        Item::Quit,
    ]
    .into_iter()
    .enumerate()
    {
        let (x, y) = lay.buttons[i].center();
        frame.run(at(x, y), game_button);
        let (down, _, _) = frame.run(pressed(at(x, y)), game_button);
        assert_eq!(down, None, "a press is not a click");
        let (up, game_reacted, _) = frame.run(released(at(x, y)), game_button);
        assert_eq!(up, Some(item), "button {i}");
        assert!(
            !game_reacted,
            "the game's button under the menu did not react"
        );
    }
}

/// While a menu is open the whole window belongs to the UI: a click beside the panel is not the game's,
/// a game button anywhere is blind; with no menu the same click reaches the game.
#[test]
fn a_menu_takes_the_whole_window_and_the_game_under_it_sees_nothing() {
    let mut m = menu();
    m.open_pause();
    let mut open = Frame::new(m);
    let game_button = Rect::new(20.0, 20.0, 100.0, 30.0);
    // On the game's own button, in the corner far from the panel.
    open.run(at(40.0, 30.0), game_button);
    let (_, reacted, over_ui) = open.run(pressed(at(40.0, 30.0)), game_button);
    assert!(!reacted, "blind: not even hovered");
    assert!(over_ui, "the press is the UI's, wherever it is");
    let (_, reacted, over_ui) = open.run(released(at(40.0, 30.0)), game_button);
    assert!(!reacted && over_ui);
    // Where nothing at all is declared, beside the panel: the window is still the menu's.
    let (_, _, over_ui) = open.run(pressed(at(900.0, 600.0)), game_button);
    assert!(over_ui, "a press beside the panel is not the game's");
    assert!(open.ui.press_consumed(sf_ui::MouseButton::Left));
    open.run(released(at(900.0, 600.0)), game_button);

    let mut closed = Frame::new(menu());
    closed.run(at(40.0, 30.0), game_button);
    closed.run(pressed(at(40.0, 30.0)), game_button);
    let (_, reacted, _) = closed.run(released(at(40.0, 30.0)), game_button);
    assert!(
        reacted,
        "the same click reaches the game when no menu is open"
    );
    let (_, _, over_ui) = closed.run(at(900.0, 600.0), game_button);
    assert!(!over_ui, "and the empty window is the game's");
}

/// The menu draws something, and more of it for the settings than for the start menu.
#[test]
fn a_menu_is_drawn_on_the_dimmed_window() {
    let mut start = menu();
    start.open_start();
    let mut settings = menu();
    settings.open_settings(Page::Keys);
    let quads = |m: Menu| {
        let mut frame = Frame::new(m);
        frame.run(at(5.0, 5.0), Rect::new(900.0, 600.0, 10.0, 10.0));
        frame.ui.draw_list().quad_count()
    };
    let (a, b) = (quads(start), quads(settings));
    println!("quads: start menu {a}, settings (keys) {b}");
    assert!(a > 10, "{a}");
    assert!(b > a, "{b} against {a}");
    // No menu: no menu quads (only the game button's).
    let mut closed = Frame::new(menu());
    closed.run(at(5.0, 5.0), Rect::new(900.0, 600.0, 10.0, 10.0));
    assert!(closed.ui.draw_list().quad_count() < a);
}

/// The buttons under the banner of a decided match: Restart on the left, Main menu on the right,
/// below the banner, and a click on one gives its item.
#[test]
fn the_banner_buttons_stand_under_the_banner_and_answer() {
    let l = look();
    let banner = crate::match_view::shipped_look().banner;
    let bottom = banner.top_px + banner.height_px;
    let click = |x: f32, y: f32| {
        let mut ui = Ui::new(UiConfig::default());
        let run = |ui: &mut Ui, input: UiInput| {
            ui.begin_frame(input, (1280, 720), 1.0);
            let got = result_buttons(ui, l, bottom);
            ui.end_frame();
            got
        };
        run(&mut ui, at(x, y));
        run(&mut ui, pressed(at(x, y)));
        run(&mut ui, released(at(x, y)))
    };
    let r = &l.result_buttons;
    let top = f32::from(bottom + r.below_banner_px);
    let y = top + f32::from(r.height_px) * 0.5;
    let half = f32::from(r.width_px) * 0.5 + f32::from(r.gap_px) * 0.5;
    assert_eq!(click(640.0 - half, y), Some(Item::Restart));
    assert_eq!(click(640.0 + half, y), Some(Item::MainMenu));
    // Above the banner's bottom edge or beside the pair there is nothing.
    assert_eq!(click(640.0, f32::from(bottom) - 5.0), None);
    assert_eq!(click(100.0, y), None);
}

/// The deck and the credits on it stay out of the edge-scroll band at every UI scale the
/// accessibility page offers (`hud.md`): a cursor is on a block or in the band, never both.
#[test]
fn the_sidebar_keeps_out_of_the_edge_band_at_every_ui_scale_of_the_settings() {
    let band = sf_engine::Bindings::builtin().edge_margin as f32;
    for (w, h) in [(1280.0, 720.0), (1920.0, 1080.0)] {
        for &scale in &look().ui_scales {
            let window = Rect::new(0.0, 0.0, w, h);
            let shipped = crate::hud_layout::shipped_look();
            let mode = crate::hud_layout::FrameMode::default();
            let lay = crate::hud_layout::layout(window, scale, shipped, band, mode, true);
            let (c, r) = (lay.deck, lay.credits);
            assert!(c.right() <= w - band, "right edge at {w}x{h} scale {scale}");
            assert!(
                c.bottom() <= h - band,
                "bottom edge at {w}x{h} scale {scale}"
            );
            assert!(
                r.right() <= w - band && r.y >= band,
                "{w}x{h} scale {scale}"
            );
        }
    }
}

/// What a closed menu costs a frame: the two calls the HUD makes around the game's panels, against the
/// plain `begin_frame` and `end_frame` they replace. A timing, not a test of behaviour: run it with
/// `cargo test --release -p sf_game --lib closed_menu -- --ignored --nocapture` (numbers in `docs/rules/menus.md`).
#[test]
#[ignore = "timing"]
fn a_closed_menu_costs_a_frame_nothing_measurable() {
    use std::time::Instant;
    const FRAMES: u32 = 200_000;
    let real = at(640.0, 360.0);
    let run = |closed_menu_calls: bool| {
        let mut ui = Ui::new(UiConfig::default());
        let started = Instant::now();
        for _ in 0..FRAMES {
            if closed_menu_calls {
                begin_frame(&mut ui, real, (1280, 720), 1.0, false);
                std::hint::black_box(finish_frame(&mut ui, real, None));
            } else {
                ui.begin_frame(real, (1280, 720), 1.0);
                ui.end_frame();
            }
        }
        started.elapsed().as_nanos() as f64 / f64::from(FRAMES)
    };
    // Alternating runs, best of each, so a busy machine shows as noise and not as a difference.
    let (mut plain, mut wrapped) = (f64::MAX, f64::MAX);
    for _ in 0..5 {
        plain = plain.min(run(false));
        wrapped = wrapped.min(run(true));
    }
    println!("per frame: plain {plain:.1} ns, with the menu calls {wrapped:.1} ns");
    assert!(wrapped < plain + 200.0, "{wrapped} against {plain}");
}

/// The tabs stand where they stood when another page is chosen: a click on a tab does not move the
/// next one away from the cursor.
#[test]
fn the_tabs_and_the_title_stay_in_place_from_page_to_page() {
    let l = look();
    for (w, h, scale) in [
        (1280, 720, 1.0),
        (1280, 720, 1.5),
        (1920, 1080, 1.0),
        (1920, 1080, 2.0),
    ] {
        let win = screen(w, h);
        let f = fit(win, scale, l);
        let mut places = Vec::new();
        for page in [Page::Keys, Page::Graphics, Page::Accessibility, Page::Sound] {
            let mut m = menu();
            m.open_settings(page);
            let model = m.model(f).unwrap();
            let lay = layout(&model, l, win, scale, &measure(scale));
            places.push((lay.tabs.clone(), lay.title, lay.panel.x, lay.panel.y));
        }
        for p in &places[1..] {
            assert_eq!(*p, places[0], "{w}x{h} at {scale}");
        }
    }
}

/// The settings screen's layout does not move the pager around: the key list takes the same height on
/// every page of it.
#[test]
fn the_key_list_keeps_its_height_from_page_to_page() {
    let l = look();
    let w = screen(1280, 720);
    let f = Fit {
        rows: 10,
        columns: 2,
    };
    let mut m = menu();
    m.open_settings(Page::Keys);
    let first = layout(&m.model(f).unwrap(), l, w, 1.0, &measure(1.0));
    m.handle(Event::Click(Item::KeysPage(1)));
    assert_eq!(m.screen(), Some(Screen::Settings(Page::Keys)));
    let second = layout(&m.model(f).unwrap(), l, w, 1.0, &measure(1.0));
    assert_eq!(first.panel, second.panel);
    assert_eq!(first.footer.len(), second.footer.len());
}

/// WP11.17a: no text of any menu screen is drawn under 12 physical pixels at 1536 x 864, at every UI
/// scale the settings offer (the floor of the theme, `Ui::text_size`).
#[test]
fn no_menu_text_is_under_12_physical_pixels_at_1536_by_864() {
    for scale in look().ui_scales.iter().copied() {
        for (name, menu) in screens() {
            let mut ui = Ui::new(UiConfig {
                scale,
                ..UiConfig::default()
            });
            let real = UiInput::default();
            begin_frame(&mut ui, real, (1536, 864), 1.0, true);
            finish_frame(&mut ui, real, Some(&menu));
            let smallest = ui.smallest_text_px();
            assert!(smallest.is_finite(), "{name}: some text is drawn");
            assert!(smallest >= 12.0, "{name} at {scale}: {smallest} px");
        }
    }
}

/// Fix round of WP11.17a: on every menu screen, at every UI scale the settings offer, every text
/// stays inside the panel (a label wider than its plate is cut short, `Ui::fit_label`).
#[test]
fn every_text_stays_inside_the_panel_at_every_offered_scale() {
    for (w, h) in [(1280u32, 720u32), (1536, 864), (1920, 1080)] {
        for scale in look().ui_scales.iter().copied() {
            for (name, menu) in screens() {
                let mut ui = Ui::new(UiConfig {
                    scale,
                    ..UiConfig::default()
                });
                let real = UiInput::default();
                begin_frame(&mut ui, real, (w, h), 1.0, true);
                finish_frame(&mut ui, real, Some(&menu));
                let model = menu.model(fit(ui.screen(), scale, look())).unwrap();
                let lay = layout(&model, look(), ui.screen(), scale, &|t: &str| {
                    ui.measure(t).0
                });
                // Scale 2 on a 720 p window may run past the window's height (see
                // `every_screen_fits_the_window_at_every_scale_the_settings_offer`); the width holds.
                let tall_enough = !(scale >= 2.0 && h < 1080);
                assert!(!ui.text_boxes().is_empty());
                for b in ui.text_boxes() {
                    let what = format!("{name} at {w}x{h} x{scale}: {b:?} outside {:?}", lay.panel);
                    assert!(
                        b.x >= lay.panel.x - 0.5 && b.right() <= lay.panel.right() + 0.5,
                        "{what}"
                    );
                    if tall_enough {
                        assert!(inside(lay.panel, *b), "{what}");
                    }
                }
            }
        }
    }
}

/// Fix round of WP11.17a: menu titles and headings are drawn in the display face of the theme, and
/// that face has a glyph of its own for every character the menu look can show (every character of
/// `menu_look.ron`, in its own case and upper case: a superset of the titles and headings).
#[test]
fn the_display_face_covers_every_menu_title_and_heading() {
    let t = sf_ui::Theme::embedded();
    assert_eq!(t.type_.title_face, sf_ui::Face::Display);
    assert_eq!(t.type_.heading_face, sf_ui::Face::Display);
    let display = sf_ui::text::Font::of(sf_ui::Face::Display);
    let text = crate::menu_look::EMBEDDED_MENU_LOOK;
    for ch in text.chars().chain(text.to_uppercase().chars()) {
        if ch.is_control() {
            continue;
        }
        assert!(display.covers(ch), "{ch:?} ({:#x})", ch as u32);
    }
    // The title of the start menu is drawn with the display face: its box is narrower than the same
    // text in the body face would be.
    let mut ui = Ui::new(UiConfig::default());
    let real = UiInput::default();
    begin_frame(&mut ui, real, (1920, 1080), 1.0, true);
    let mut m = menu();
    m.open_start();
    finish_frame(&mut ui, real, Some(&m));
    let title = look().words.game_title.to_uppercase();
    let px = f32::from(look().panel.title_px);
    let tracking = (px * f32::from(t.type_.heading_tracking_pct) / 100.0).round();
    let display_w = ui
        .measure_face(sf_ui::Face::Display, &title, px, tracking)
        .0;
    let body_w = ui.measure_face(sf_ui::Face::Body, &title, px, tracking).0;
    assert!(display_w < body_w);
    assert!(
        ui.text_boxes()
            .iter()
            .any(|b| (b.w - display_w).abs() < 0.01),
        "the title box is the display face's"
    );
}

// --- WP15.1b-2: the setup screen --------------------------------------------------------------------------------

/// The windows of the brief: the smallest and the largest, and the common ones between.
const WINDOWS: [(u32, u32); 6] = [
    (800, 480),
    (1280, 720),
    (1920, 1080),
    (2560, 1440),
    (3440, 1440),
    (1024, 600),
];

fn ten_maps() -> Menu {
    let mut m = menu();
    m.open_start();
    m.handle(Event::Click(Item::StartAiMatch));
    let mut rows: Vec<_> = (0..9)
        .map(|i| {
            fake_row(
                &format!("m{i}"),
                &format!("Map number {i}"),
                (96 + i, 96),
                2,
            )
        })
        .collect();
    rows.push(broken_row("m9", "A broken one", "match file: cannot read"));
    m.set_map_rows(rows);
    m
}

/// Ten maps, one of them broken, at every window and UI scale: every page's controls lie inside the panel, none on
/// another, the panel inside the window wherever the other menus fit, every playable map has a button on some
/// page, and Start and Back are on every page.
#[test]
fn ten_maps_fit_every_window_and_scale_with_a_button_for_each() {
    let l = look();
    for (w, h) in WINDOWS {
        for &scale in &l.ui_scales {
            let win = screen(w, h);
            let fit = fit(win, scale, l);
            let mut m = ten_maps();
            let tall_enough = !(scale >= 2.0 && h < 1080);
            let mut picked = Vec::new();
            for _ in 0..12 {
                let model = m.model(fit).unwrap();
                let lay = layout(&model, l, win, scale, &measure(scale));
                let what = format!("{w}x{h} scale {scale}");
                assert!(
                    lay.panel.x >= 0.0 && lay.panel.right() <= win.right(),
                    "{what}: width"
                );
                if tall_enough {
                    assert!(inside(win, lay.panel), "{what}: {:?}", lay.panel);
                }
                let all = controls(&model, &lay);
                for (r, item) in &all {
                    assert!(inside(lay.panel, *r), "{what}: {item:?} at {r:?}");
                    assert!(r.w >= 1.0 && r.h >= 1.0, "{what}: {item:?}");
                }
                for (i, (a, ia)) in all.iter().enumerate() {
                    for (b, ib) in &all[i + 1..] {
                        assert!(!overlap(*a, *b), "{what}: {ia:?} and {ib:?}");
                    }
                }
                let items: Vec<Item> = all.iter().map(|c| c.1).collect();
                assert!(items.contains(&Item::StartSkirmish), "{what}");
                assert!(items.contains(&Item::Back), "{what}");
                if let Some(p) = lay.preview {
                    assert!(inside(lay.panel, p), "{what}: picture {p:?}");
                    for (r, item) in &all {
                        assert!(!overlap(p, *r), "{what}: picture over {item:?}");
                    }
                    for r in &lay.rows {
                        assert!(
                            !overlap(p, r.rect) || r.rect.w <= 0.0,
                            "{what}: picture over a row"
                        );
                    }
                }
                picked.extend(items.iter().filter_map(|i| match i {
                    Item::PickMap(n) => Some(*n),
                    _ => None,
                }));
                let next = all.iter().rev().find_map(|(_, i)| match i {
                    Item::MapsPage(n) => Some(*n),
                    _ => None,
                });
                // The page row has Previous then Next: the last page item is Next; it only turns when enabled.
                let Some(n) = next else { break };
                let before = m.model(fit).unwrap();
                m.handle(Event::Click(Item::MapsPage(n)));
                if m.model(fit).unwrap() == before {
                    break;
                }
            }
            picked.sort_unstable();
            picked.dedup();
            assert_eq!(
                picked,
                (0..9).collect::<Vec<_>>(),
                "{w}x{h} scale {scale}: every playable map has a button on some page"
            );
        }
    }
}

/// The picture: where the window is wide and high enough it stands at the right of the rows, a square inside the
/// panel; on the smallest windows it is left out and the rows keep the whole width.
#[test]
fn the_picture_stands_beside_the_rows_on_a_big_window_and_is_left_out_on_a_small_one() {
    let l = look();
    let m = ten_maps();
    let win = screen(2560, 1440);
    let model = m.model(fit(win, 1.0, l)).unwrap();
    let lay = layout(&model, l, win, 1.0, &measure(1.0));
    let p = lay.preview.expect("a picture on a big window");
    assert_eq!(p.w, p.h);
    assert_eq!(p.w, px(l.skirmish.preview.side_px, 1.0));
    assert!(inside(lay.panel, p));
    let widest = lay.rows.iter().map(|r| r.rect.right()).fold(0.0, f32::max);
    assert!(widest <= p.x, "the rows end before the picture");
    // The same screen with no picture is wider in its rows.
    let small = screen(800, 480);
    let model = m.model(fit(small, 1.0, l)).unwrap();
    assert!(model.preview.is_none());
    assert!(
        layout(&model, l, small, 1.0, &measure(1.0))
            .preview
            .is_none()
    );
}

/// The corners of quad `i` of what was drawn, and its colour.
fn quad(ui: &Ui, i: usize) -> (Rect, [u8; 4]) {
    let v = ui.draw_list().quad_vertices(i);
    let (a, b) = (v[0].pos, v[2].pos);
    (Rect::new(a[0], a[1], b[0] - a[0], b[1] - a[1]), v[0].color)
}

/// One frame of the menu alone, as the HUD makes it; the item that was clicked.
fn shown(ui: &mut Ui, m: &Menu, input: UiInput) -> Option<Item> {
    begin_frame(ui, input, (2560, 1440), 1.0, true);
    finish_frame(ui, input, Some(m))
}

/// The setup screen as it reaches the draw list. The ground of the chosen map is one quad, where the layout has the
/// picture, with the texels the radar paints for that map. On it stands one square for each player: at that player's
/// start cell and in the colour of that player's dots on the radar, in the standard colours and in the colour-blind
/// set. The word "You" stands beside the square of player 0 and nowhere else. A press and a release of the left
/// button on a row's Choose button give that row; the next frame shows its map, and a closed menu holds no picture.
#[test]
fn the_setup_screen_draws_the_map_with_the_players_marks_and_a_click_chooses() {
    use crate::settings::PaletteChoice;
    let v = &look().skirmish.preview;
    let assets = sf_engine::AssetRoot::resolve().root().to_path_buf();
    let mut hud = crate::hud::Hud::new(&assets);
    let mut colours = Vec::new();
    for choice in [PaletteChoice::Standard, PaletteChoice::ColourBlind] {
        let mut m = ten_maps();
        m.set_settings(Settings {
            palette: choice,
            ..Settings::default()
        });
        hud.set_owner_dots(crate::palette::minimap_dots(choice));
        let mut ui = Ui::new(UiConfig::default());
        ui.record_texts();
        assert_eq!(shown(&mut ui, &m, UiInput::default()), None);
        let model = m.model(fit(ui.screen(), ui.scale(), look())).unwrap();
        let lay = layout(&model, look(), ui.screen(), ui.scale(), &|t: &str| {
            ui.measure(t).0
        });
        // The map of `fake_row` is 24 x 16 cells: the whole width inside the frame, centred in height.
        let inner = lay.preview.expect("a picture").inset(1.0);
        let cell = inner.w / 24.0;
        let top = inner.y + (inner.h - 16.0 * cell) * 0.5;
        let texels = |ui: &Ui, chosen: usize| {
            let row = &m.map_rows()[chosen];
            let mut radar = row.info().unwrap().preview.ground.clone();
            radar.fit(
                crate::radar_look::shipped(),
                (inner.w, 16.0 * cell),
                ui.scale(),
            );
            ui.map_texels().layer(0) == Some(&radar.image().rgba[..])
        };
        let quads = ui.draw_list().quad_count();
        let maps: Vec<usize> = ui
            .draw_list()
            .quad_textures()
            .enumerate()
            .filter(|(_, t)| *t == sf_ui::Texture::Map)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(maps.len(), 1, "the ground is one quad");
        let (ground, _) = quad(&ui, maps[0]);
        for (got, want) in [
            (ground.x, inner.x),
            (ground.y, top),
            (ground.w, inner.w),
            (ground.h, 16.0 * cell),
        ] {
            assert!((got - want).abs() <= 0.51, "{ground:?} in {inner:?}");
        }
        assert!(texels(&ui, 0) && !texels(&ui, 1), "the chosen map's ground");
        // The marks, over the ground: player 0 on cell (2, 13), player 1 on (21, 2).
        let mark = f32::from(v.mark_px);
        let marks: Vec<(Rect, [u8; 4])> = (maps[0] + 1..quads)
            .filter(|&i| {
                // Plain squares only, no letters: their corners read one texel.
                let v = ui.draw_list().quad_vertices(i);
                v[0].uv == v[2].uv
            })
            .map(|i| quad(&ui, i))
            .filter(|(r, _)| (r.w, r.h) == (mark, mark) && inside(inner, *r))
            .collect();
        let want = [(0u8, 2.0f32, 13.0f32), (1, 21.0, 2.0)].map(|(player, x, y)| {
            let at = |c: f32| (c - mark * 0.5).round();
            let (cx, cy) = (inner.x + (x + 0.5) * cell, top + (y + 0.5) * cell);
            (
                Rect::new(at(cx), at(cy), mark, mark),
                hud.owner_dot(player).to_array(),
            )
        });
        assert_eq!(marks, want, "{choice:?}");
        colours.extend(marks.iter().map(|m| m.1));
        // The own start is named: centred just below its square (the map's own start is at the bottom left).
        let you: Vec<Rect> = ui
            .texts()
            .filter(|(t, _)| *t == v.you)
            .map(|(_, r)| r)
            .collect();
        assert_eq!(you.len(), 1);
        let gap = you[0].y - want[0].0.bottom();
        assert!((0.0..12.0).contains(&gap), "{:?} {:?}", you[0], want[0].0);
        let middle = you[0].center().0 - want[0].0.center().0;
        assert!(middle.abs() < 2.0, "{:?} {:?}", you[0], want[0].0);
        assert!(inside(inner, you[0]));

        // A press on Choose of the second map is no click yet; the release is.
        let (rect, _) = controls(&model, &lay)
            .into_iter()
            .find(|(_, i)| *i == Item::PickMap(1))
            .unwrap();
        let over = UiInput {
            cursor: Some(rect.center()),
            ..UiInput::default()
        };
        let press = UiInput {
            down: [true, false, false],
            pressed: [true, false, false],
            ..over
        };
        let release = UiInput {
            released: [true, false, false],
            ..over
        };
        assert_eq!(shown(&mut ui, &m, press), None);
        assert_eq!(shown(&mut ui, &m, release), Some(Item::PickMap(1)));
        assert_eq!(shown(&mut ui, &m, over), None);
        m.handle(Event::Click(Item::PickMap(1)));
        shown(&mut ui, &m, over);
        assert!(m.chosen_map() == Some(1) && ui.map_texels().len() == 1);
        let mut second = m.map_rows()[1].info().unwrap().preview.ground.clone();
        second.fit(
            crate::radar_look::shipped(),
            (inner.w, 16.0 * cell),
            ui.scale(),
        );
        assert_eq!(ui.map_texels().layer(0), Some(&second.image().rgba[..]));
        m.handle(Event::Click(Item::Back));
        shown(&mut ui, &m, over);
        assert!(ui.map_texels().is_empty(), "freed with the screen");
    }
    // The human is red and the computer blue on the radar, and the second set is another one.
    assert_eq!(colours[0], [230, 70, 60, 255]);
    assert_eq!(colours[1], [70, 130, 240, 255]);
    assert_ne!(colours[..2], colours[2..]);
}

/// The word is centred just below the square of the player's own start, above it where there is no room below, and
/// stays on the picture in the four corners.
#[test]
fn the_word_at_the_own_start_stays_on_the_picture() {
    let v = &look().skirmish.preview;
    let map = sf_data::map::generate::generate_cells(24, 24, 1);
    for (x, y) in [(0, 0), (23, 0), (0, 23), (23, 23), (12, 12)] {
        let picture = MapPreview::new(&map, vec![(0, x, y)]);
        let mut ui = Ui::new(UiConfig::default());
        ui.record_texts();
        ui.begin_frame(UiInput::default(), (400, 400), 1.0);
        let frame = Rect::new(50.0, 60.0, 220.0, 220.0);
        draw_preview(&mut ui, look(), frame, &picture, None);
        ui.end_frame();
        let (_, at) = ui.texts().find(|(t, _)| *t == v.you).expect("the word");
        assert!(inside(frame, at), "({x}, {y}): {at:?}");
        let cell = 218.0 / 24.0;
        let (mx, my) = (
            frame.x + 1.0 + (x as f32 + 0.5) * cell,
            frame.y + 1.0 + (y as f32 + 0.5) * cell,
        );
        let mid = at.x + at.w * 0.5;
        if x == 0 || x == 23 {
            // Pushed back inside the picture at the sides.
            assert!(mid > frame.x && mid < frame.right(), "({x}, {y})");
        } else {
            assert!((mid - mx).abs() <= 1.0, "({x}, {y}): centred, {at:?}");
        }
        assert_eq!(
            at.y < my,
            y == 23,
            "({x}, {y}): below, above at the bottom edge"
        );
    }
}

/// On the shipped maps the word at the human's start covers no ore cell and stays inside the picture: the
/// nearest ore field is what the player looks for there.
#[test]
fn the_word_covers_no_ore_on_the_shipped_maps() {
    let v = &look().skirmish.preview;
    let assets = sf_engine::AssetRoot::resolve().root().to_path_buf();
    let rows = crate::map_list::read_list(&assets);
    assert_eq!(rows.len(), 7);
    for row in &rows {
        let info = row.info().unwrap();
        let map = sf_data::map::Map::load(&assets.join("maps").join(&row.id)).unwrap();
        let layer = map.terrain().expect("a terrain layer");
        let (cw, ch) = info.cells;
        assert_eq!((cw, ch), (layer.width(), layer.height()), "{}", row.id);
        let mut ui = Ui::new(UiConfig::default());
        ui.record_texts();
        ui.begin_frame(UiInput::default(), (800, 800), 1.0);
        // As large as the screen shows it at UI scale 1.
        let side = f32::from(v.side_px);
        let frame = Rect::new(50.0, 50.0, side, side);
        draw_preview(&mut ui, look(), frame, &info.preview, None);
        ui.end_frame();
        let (_, at) = ui.texts().find(|(t, _)| *t == v.you).expect("the word");
        let pad = f32::from(v.you_pad_px);
        let plate = Rect::new(at.x - pad, at.y, at.w + 2.0 * pad, at.h);
        let inner = frame.inset(1.0);
        assert!(inside(inner, plate), "{}: {plate:?} in {inner:?}", row.id);
        let (sx, sy) = (inner.w / cw as f32, inner.h / ch as f32);
        for cy in 0..ch {
            for cx in 0..cw {
                if layer.get(cx, cy) != Some(4) {
                    continue;
                }
                // The radar draws an ore field as a mark of about four cells; keep two cells clear all round.
                let cell = Rect::new(
                    inner.x + (cx as f32 - 2.0) * sx,
                    inner.y + (cy as f32 - 2.0) * sy,
                    5.0 * sx,
                    5.0 * sy,
                );
                let apart = cell.right() <= plate.x
                    || cell.x >= plate.right()
                    || cell.bottom() <= plate.y
                    || cell.y >= plate.bottom();
                assert!(apart, "{}: the word covers the ore at ({cx}, {cy})", row.id);
            }
        }
    }
}

/// The positions `scripts/menus_e2e.py` clicks at, at UI scale 1 in 1280 x 720 (the script runs on Linux by hand, so a
/// changed menu shows here first): the buttons of the start menu and the pause menu, and the setup screen with the
/// five shipped maps.
#[test]
fn the_clicks_of_the_end_to_end_script_meet_their_buttons() {
    let l = look();
    let win = screen(1280, 720);
    let at = |m: &Menu, x: f32, y: f32| {
        let model = m.model(fit(win, 1.0, l)).unwrap();
        hit(&model, &layout(&model, l, win, 1.0, &measure(1.0)), x, y)
    };
    let mut m = menu();
    m.open_start();
    let start = [
        Item::OpenCampaign,
        Item::StartMatch,
        Item::StartAiMatch,
        Item::CycleAiLevel,
        Item::StartSandbox,
        Item::OpenSaves,
        Item::WatchLast,
        Item::OpenSettings,
        Item::Quit,
    ];
    let mut p = menu();
    p.open_pause();
    let pause = [
        Item::Resume,
        Item::QuickSave,
        Item::OpenSaves,
        Item::Restart,
        Item::OpenSettings,
        Item::MainMenu,
        Item::Quit,
    ];
    // `button_y` of the script.
    let y = |n: usize, i: usize| ((720 - (18 + 36 + 8 + n * 46 - 8 + 18)) / 2 + 81 + i * 46) as f32;
    for (menu, items) in [(&m, &start[..]), (&p, &pause[..])] {
        for (i, item) in items.iter().enumerate() {
            assert_eq!(at(menu, 640.0, y(items.len(), i)), Some(*item));
        }
    }
    m.handle(Event::Click(Item::StartAiMatch));
    m.set_map_rows(
        (1..6)
            .map(|i| fake_row(&format!("m{i}"), &format!("Map {i}"), (96, 96), 2))
            .collect(),
    );
    // SKIRMISH of the script.
    for (x, y, item) in [
        (600.0, 252.0, Item::CycleAiLevel),
        (758.0, 286.0, Item::PickMap(0)),
        (758.0, 320.0, Item::PickMap(1)),
        (758.0, 422.0, Item::PickMap(4)),
        (268.0, 510.0, Item::StartSkirmish),
        (1012.0, 510.0, Item::Back),
    ] {
        assert_eq!(at(&m, x, y), Some(item), "({x}, {y})");
    }
}

/// The name of the chosen map stands under the picture when the rows are tall enough to hold both; it never
/// leaves the panel or reaches the footer, and a window with no picture has no caption.
#[test]
fn the_map_name_stands_under_the_picture_only_where_there_is_room() {
    let l = look();
    let build = |n: u32| {
        let mut m = menu();
        m.open_start();
        m.handle(Event::Click(Item::StartAiMatch));
        m.set_map_rows(
            (0..n)
                .map(|i| fake_row(&format!("m{i}"), &format!("Map {i}"), (96, 96), 2))
                .collect(),
        );
        m
    };
    let win = screen(1920, 1080);
    // Five maps: the rows are taller than the picture and its line.
    let model = build(5).model(fit(win, 1.0, l)).unwrap();
    assert_eq!(model.preview_name.as_deref(), Some("Map 0"));
    let lay = layout(&model, l, win, 1.0, &measure(1.0));
    let (p, c) = (lay.preview.unwrap(), lay.preview_caption.expect("room"));
    assert!(c.y >= p.bottom() && inside(lay.panel, c));
    assert!(c.bottom() <= lay.footer[0].y, "{c:?} {:?}", lay.footer);
    // One map: the picture is taller than the rows, and the panel grows by the line.
    let model = build(1).model(fit(win, 1.0, l)).unwrap();
    let lay = layout(&model, l, win, 1.0, &measure(1.0));
    let (p, c) = (lay.preview.unwrap(), lay.preview_caption.expect("room"));
    assert!(c.y >= p.bottom() && inside(lay.panel, c));
    // A window too low for the panel with the line: the picture stays, the line goes.
    let low = screen(1920, lay.panel.h as u32 + 10);
    let lay2 = layout(&model, l, low, 1.0, &measure(1.0));
    assert!(lay2.preview.is_some() && lay2.preview_caption.is_none());
    assert!(lay2.panel.h < lay.panel.h);
    // A small window: no picture, no caption.
    let small = screen(800, 480);
    let model = build(5).model(fit(small, 1.0, l)).unwrap();
    assert!(model.preview_name.is_none());
    assert!(
        layout(&model, l, small, 1.0, &measure(1.0))
            .preview_caption
            .is_none()
    );
}

/// The setup screen's plates: Start is the primary button and Back a plain one, Start is an ordinary disabled button
/// while no map can be played, the chosen map has the plate of a choice, and every row has its band, inside the panel
/// and clear of the next one.
#[test]
fn start_stands_out_from_back_and_every_row_has_its_band() {
    let win = screen(1920, 1080);
    for playable in [true, false] {
        let mut m = ten_maps();
        if !playable {
            m.set_map_rows(vec![broken_row("a", "A", "x")]);
        }
        let mut ui = Ui::new(UiConfig::default());
        begin_frame(&mut ui, UiInput::default(), (1920, 1080), 1.0, true);
        finish_frame(&mut ui, UiInput::default(), Some(&m));
        let model = m.model(fit(win, 1.0, look())).unwrap();
        let lay = layout(&model, look(), win, 1.0, &|t: &str| ui.measure(t).0);
        let plates = ui.theme().plates.clone();
        let (start, back) = (lay.footer[0], lay.footer[1]);
        let want = if playable { vec![start] } else { Vec::new() };
        assert_eq!(ui.boxes_of(&plates.primary), want);
        assert_eq!(ui.boxes_of(&plates.off).contains(&start), !playable);
        assert!(ui.boxes_of(&plates.button).contains(&back));
        let chosen = ui.boxes_of(&plates.chosen);
        assert_eq!(!chosen.is_empty(), playable);
        assert!(chosen.iter().all(|c| *c == chosen[0]), "one chosen map");
        let bands = ui.boxes_of(&plates.row);
        assert_eq!(bands.len(), lay.rows.len());
        for (band, row) in bands.iter().zip(&lay.rows) {
            assert!(inside(lay.panel, *band) && inside(*band, row.rect));
        }
        assert!(bands.windows(2).all(|b| b[0].bottom() <= b[1].y));
        if let Some(picture) = lay.preview {
            assert!(bands.iter().all(|b| b.right() <= picture.x));
        }
    }
}

// --- WP12.8-6: the campaign and the result of a mission ----------------------------------------------------------

/// Ten missions at every window from 800 x 480 to 3440 x 1440 and every UI scale: on each page the controls lie inside
/// the panel and apart, the panel inside the window wherever the other menus fit, it keeps its place from page to page,
/// Start and Back are there, and every mission has a button on some page.
#[test]
fn ten_missions_fit_every_window_and_scale_with_a_button_for_each() {
    let l = look();
    for (w, h) in WINDOWS {
        for &scale in &l.ui_scales {
            let win = screen(w, h);
            let fit = fit(win, scale, l);
            let mut m = ten_missions();
            let tall_enough = !(scale >= 2.0 && h < 1080);
            let what = format!("{w}x{h} scale {scale}");
            let mut picked = Vec::new();
            let mut panel = None;
            for page in 0..10 {
                m.handle(Event::Click(Item::MissionsPage(page)));
                let model = m.model(fit).unwrap();
                let lay = layout(&model, l, win, scale, &measure(scale));
                assert!(
                    lay.panel.x >= 0.0 && lay.panel.right() <= win.right(),
                    "{what}: width"
                );
                if tall_enough {
                    assert!(inside(win, lay.panel), "{what}: {:?}", lay.panel);
                }
                assert_eq!(*panel.get_or_insert(lay.panel), lay.panel, "{what}");
                let all = controls(&model, &lay);
                for (i, (a, ia)) in all.iter().enumerate() {
                    assert!(inside(lay.panel, *a), "{what}: {ia:?} at {a:?}");
                    for (b, ib) in &all[i + 1..] {
                        assert!(!overlap(*a, *b), "{what}: {ia:?} and {ib:?}");
                    }
                    // The line about the chosen mission stands clear of every control.
                    let about = lay.rows.last().unwrap().rect;
                    assert!(!overlap(about, *a), "{what}: {ia:?} over the line");
                }
                let items: Vec<Item> = all.iter().map(|c| c.1).collect();
                assert!(items.contains(&Item::StartMission) && items.contains(&Item::Back));
                picked.extend(items.iter().filter_map(|i| match i {
                    Item::PickMission(n) => Some(*n),
                    _ => None,
                }));
            }
            picked.sort_unstable();
            picked.dedup();
            assert_eq!(picked, (0..10).collect::<Vec<_>>(), "{what}");
        }
    }
}

/// No empty middle: what a map says of itself reaches to near its button, on a window with the picture.
#[test]
fn the_columns_of_the_map_list_leave_no_empty_middle() {
    let win = screen(1920, 1080);
    let m = ten_maps();
    let model = m.model(fit(win, 1.0, look())).unwrap();
    let mut ui = Ui::new(UiConfig::default());
    ui.begin_frame(UiInput::default(), (1920, 1080), 1.0);
    let lay = layout(&model, look(), win, 1.0, &|t: &str| ui.measure(t).0);
    let mut rows = 0;
    for (placed, row) in lay.rows.iter().zip(&model.rows) {
        let Row::Setting { controls, .. } = row else {
            continue;
        };
        if let ([info, _], [at, button]) = (&controls[..], &placed.controls[..])
            && info.plain
        {
            let w = ui.measure(&info.text).0;
            assert!(w <= at.w, "{}: cut short", info.text);
            assert!(
                button.x - (at.x + w) <= 60.0,
                "{}: a gap of {} (text {w}, its half {})",
                info.text,
                button.x - (at.x + w),
                at.w
            );
            rows += 1;
        }
    }
    assert!(rows > 0);
}

/// The result of a mission fits the same windows, and is narrower than the lists.
#[test]
fn the_result_of_a_mission_fits_every_window_and_scale() {
    let l = look();
    for (w, h) in WINDOWS {
        for &scale in &l.ui_scales {
            for won in [true, false] {
                let win = screen(w, h);
                let model = mission_over(won).model(fit(win, scale, l)).unwrap();
                let lay = layout(&model, l, win, scale, &measure(scale));
                let what = format!("{w}x{h} scale {scale} won {won}");
                if !(scale >= 2.0 && h < 1080) {
                    assert!(inside(win, lay.panel), "{what}: {:?}", lay.panel);
                }
                let all = controls(&model, &lay);
                for (i, (a, ia)) in all.iter().enumerate() {
                    assert!(inside(lay.panel, *a), "{what}: {ia:?}");
                    for (b, ib) in &all[i + 1..] {
                        assert!(!overlap(*a, *b), "{what}: {ia:?} and {ib:?}");
                    }
                }
            }
        }
    }
    let win = screen(1920, 1080);
    let wide = |m: &Menu| {
        let model = m.model(fit(win, 1.0, l)).unwrap();
        layout(&model, l, win, 1.0, &measure(1.0)).panel.w
    };
    assert_eq!(wide(&mission_over(true)), 640.0);
    assert_eq!(wide(&ten_missions()), 900.0);
}

/// The way from a pointer to the item: Choose of the first mission and Start, pressed and released.
#[test]
fn a_press_and_release_choose_and_start_a_mission() {
    let l = look();
    let win = screen(1280, 720);
    let mut frame = Frame::new(ten_missions());
    let model = ten_missions().model(fit(win, 1.0, l)).unwrap();
    let lay = layout(&model, l, win, 1.0, &measure(1.0));
    for want in [Item::PickMission(0), Item::StartMission] {
        let (rect, _) = controls(&model, &lay)
            .into_iter()
            .find(|c| c.1 == want)
            .expect("its button");
        let (x, y) = rect.center();
        let game_button = Rect::new(0.0, 0.0, 1.0, 1.0);
        frame.run(at(x, y), game_button);
        frame.run(pressed(at(x, y)), game_button);
        let (up, _, _) = frame.run(released(at(x, y)), game_button);
        assert_eq!(up, Some(want));
    }
}

/// WP11.17n: in a list (the campaign, the map choice, the result of a mission) the text of a row stands 12 px
/// (at scale 1.0) from the edge of its band, left and right: the label, the buttons, a heading and the lines of a
/// note under it. On a narrow column the space shrinks to a twentieth of it and is never negative.
#[test]
fn the_text_of_a_list_row_keeps_off_the_edge_of_its_band() {
    let l = look();
    let win = screen(1920, 1080);
    for (name, menu) in [
        ("campaign", ten_missions()),
        ("maps", ten_maps()),
        ("result", mission_over(true)),
    ] {
        let model = menu.model(fit(win, 1.0, l)).unwrap();
        let lay = layout(&model, l, win, 1.0, &measure(1.0));
        let mut seen = 0;
        for (placed, row) in lay.rows.iter().zip(&model.rows) {
            let band = placed.rect;
            match row {
                Row::Setting { .. } => {
                    assert_eq!(placed.label.x - band.x, 12.0, "{name}: label");
                    if let Some(last) = placed.controls.last() {
                        assert_eq!(band.right() - last.right(), 12.0, "{name}: buttons");
                    }
                    seen += 1;
                }
                Row::Heading(_) | Row::Note(_) => {
                    assert_eq!(placed.label.x - band.x, 12.0, "{name}: heading or note");
                    assert_eq!(band.right() - placed.label.right(), 12.0, "{name}");
                    seen += 1;
                }
                Row::Spacer => {}
            }
        }
        assert!(seen > 0, "{name}");
    }
    // A column too narrow for 12 px: a twentieth of it, and every row still inside its band.
    let small = screen(800, 480);
    let model = ten_missions().model(fit(small, 0.75, l)).unwrap();
    let lay = layout(&model, l, small, 0.75, &measure(0.75));
    for placed in &lay.rows {
        assert!(
            placed.label.x >= placed.rect.x && placed.label.right() <= placed.rect.right() + 0.01
        );
    }
}

/// WP11.17n: the heading row under the missions is drawn larger than the body text of the same screen, by the theme's
/// `heading_text_pct` (the condensed face looks small at the body's size).
#[test]
fn the_heading_rows_are_drawn_larger_than_the_body() {
    let win = screen(1920, 1080);
    let m = ten_missions();
    let model = m.model(fit(win, 1.0, look())).unwrap();
    let heading = model
        .rows
        .iter()
        .find_map(|r| match r {
            Row::Heading(t) => Some(t.to_uppercase()),
            _ => None,
        })
        .expect("a heading under the missions");
    let mut ui = Ui::new(UiConfig::default());
    ui.record_texts();
    begin_frame(&mut ui, UiInput::default(), (1920, 1080), 1.0, true);
    finish_frame(&mut ui, UiInput::default(), Some(&m));
    let texts: Vec<(String, Rect)> = ui.texts().map(|(t, b)| (t.to_owned(), b)).collect();
    let head = texts
        .iter()
        .find(|(t, _)| *t == heading)
        .expect("drawn in capitals");
    let label = model
        .rows
        .iter()
        .find_map(|r| match r {
            Row::Setting { label, .. } => Some(label.clone()),
            _ => None,
        })
        .unwrap();
    let body = texts
        .iter()
        .find(|(t, _)| *t == label)
        .expect("a body text");
    let pct = f32::from(ui.theme().type_.heading_text_pct);
    let want = (ui.text_px() * pct / 100.0).round();
    assert!(head.1.h > body.1.h, "{:?} against {:?}", head.1, body.1);
    assert!(
        (head.1.h / body.1.h - want / ui.text_px()).abs() < 0.12,
        "{:?} {:?} {want}",
        head.1,
        body.1
    );
}

/// WP12.8-9: the level button keeps its padding at 1366 x 768, so it is in capitals like Start and Back.
#[test]
fn the_level_button_is_drawn_in_capitals_at_1366() {
    let mut m = ten_missions();
    for word in ["DIFFICULTY: NORMAL", "DIFFICULTY: HARD", "DIFFICULTY: EASY"] {
        let mut ui = Ui::new(UiConfig::default());
        begin_frame(&mut ui, UiInput::default(), (1366, 768), 1.0, true);
        ui.record_texts();
        finish_frame(&mut ui, UiInput::default(), Some(&m));
        assert!(ui.texts().any(|(t, _)| t == word), "{word}");
        m.handle(Event::Click(Item::CycleDifficulty));
    }
}
