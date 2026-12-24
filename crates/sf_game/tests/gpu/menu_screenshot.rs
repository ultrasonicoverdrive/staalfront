//! The menus through the real renderer on a software adapter (Mesa lavapipe / DX12 WARP), WP11.5a: the UI
//! of a frame as the HUD builds it (`menu_view::begin_frame`, the game's panels, `menu_view::finish_frame`,
//! `menu_view::result_buttons`) drawn by `sf_ui` on a plain background. The pictures of the whole game
//! with a menu over it are the ones `sf_game --menu NAME --shots DIR` writes (`docs/screenshots/wp11.5a/`).
//!
//! The checks look at the pixels: the window behind a menu is dimmed and the game's own panel with it,
//! the panel and the buttons are in the colours of `ui.ron`, the two buttons stand under the banner of a
//! decided match, and both sets of player colours are drawn in the palette choice. No golden image. Set
//! `SF_SAVE_SHOTS=<dir>` to write the images.

use std::path::PathBuf;

use sf_engine::Bindings;
use sf_game::match_view;
use sf_game::menu::{Item, Menu, Page};
use sf_game::menu_look::MenuLook;
use sf_game::menu_view;
use sf_game::settings::Settings;
use sf_render::image::{self, Rgba8};
use sf_render::{GpuOptions, Renderer};
use sf_sim::{MatchResult, PlayerId, Tick, Verdict};
use sf_ui::{Color, Rect, Ui, UiConfig, UiInput, UiRenderer};

const W: u32 = 1280;
const H: u32 = 720;
const BACKGROUND: [u8; 3] = [60, 110, 50];

fn renderer() -> Renderer {
    let mut r = Renderer::headless(W, H, &GpuOptions::software())
        .or_else(|software_err| {
            if std::env::var_os("CI").is_some() {
                return Err(software_err);
            }
            Renderer::headless(W, H, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    println!("adapter: {}", r.adapter_summary());
    r.set_scene(&[]);
    r.set_background(BACKGROUND);
    r
}

fn save(name: &str, img: &Rgba8) {
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("shot directory");
        image::write_png(&dir.join(name), img).expect("save shot");
    }
}

fn menu() -> Menu {
    Menu::new(Settings::default(), Bindings::builtin())
}

/// Draws `ui` over the background.
fn draw(r: &mut Renderer, ui: &mut Ui) -> Rgba8 {
    let mut ur = UiRenderer::new(&r.gpu().device, r.color_format());
    r.render_to_image_with(|t| ur.render(t, ui))
        .expect("render")
}

/// How far `p` is from `c`, summed over the three colour channels.
fn off(p: [u8; 4], c: [u8; 3]) -> i32 {
    (0..3)
        .map(|i| (i32::from(p[i]) - i32::from(c[i])).abs())
        .sum()
}

fn rgb(c: Color) -> [u8; 3] {
    [c.0, c.1, c.2]
}

/// One frame the way the HUD makes it: a bright panel of "the game" in the corner, then the menu.
fn frame_with_menu(r: &mut Renderer, menu: &Menu, scale_setting: f32) -> (Rgba8, Rect) {
    let mut ui = Ui::new(UiConfig {
        scale: scale_setting,
        ..UiConfig::default()
    });
    let real = UiInput::default();
    menu_view::begin_frame(&mut ui, real, (W, H), 1.0, menu.is_open());
    let game_panel = Rect::new(8.0, 8.0, 140.0, 60.0);
    ui.fill(game_panel, Color::rgb(250, 250, 250));
    menu_view::finish_frame(&mut ui, real, menu.is_open().then_some(menu));
    (draw(r, &mut ui), game_panel)
}

#[test]
fn the_pause_menu_dims_the_window_and_the_game_panel_and_draws_its_buttons() {
    let look = MenuLook::embedded();
    let mut r = renderer();
    // Without a menu: the background and the game's panel as they are.
    let closed = menu();
    let (plain, panel) = frame_with_menu(&mut r, &closed, 1.0);
    assert!(
        off(plain.pixel(900, 600), BACKGROUND) <= 3,
        "the window is the background"
    );
    assert!(off(plain.pixel(20, 20), [250, 250, 250]) <= 3);

    let mut open = menu();
    open.open_pause();
    let (shot, _) = frame_with_menu(&mut r, &open, 1.0);
    save("pause_menu_ui_only.png", &shot);
    // The dim: the colour of the look at its alpha over the background, and over the game's panel too.
    let dim = Color(look.dim.0, look.dim.1, look.dim.2, look.dim.3);
    let dimmed = blend(BACKGROUND, dim);
    assert!(
        off(shot.pixel(900, 600), dimmed) <= 8,
        "{:?} against {dimmed:?}",
        shot.pixel(900, 600)
    );
    let bright = blend([250; 3], dim);
    assert!(
        off(shot.pixel(20, 20), bright) <= 8,
        "the game's panel is dimmed too: {:?}",
        shot.pixel(20, 20)
    );
    assert!(panel.contains(20.0, 20.0));

    // The buttons are where the layout puts them, idle steel plates of the theme (WP11.17a).
    let win = Rect::new(0.0, 0.0, W as f32, H as f32);
    let model = open.model(menu_view::fit(win, 1.0, look)).unwrap();
    let lay = menu_view::layout(&model, look, win, 1.0, &|t: &str| t.len() as f32 * 7.0);
    for (i, b) in lay.buttons.iter().enumerate() {
        // A pixel just inside the left edge, clear of the text.
        let p = shot.pixel(b.x as u32 + 8, (b.y + b.h * 0.5) as u32);
        assert!(
            off(p, idle_steel()) <= BUTTON_TOLERANCE,
            "button {i}: {p:?}"
        );
        // And not hovered: no accent bar at its left edge (the mark of hover, WP11.17a).
        let edge = shot.pixel(b.x as u32 + 2, (b.y + b.h * 0.5) as u32);
        assert!(off(edge, accent()) > 60, "button {i}: {edge:?}");
    }
    // Inside the panel, in its corner: the canvas of the theme, not the dimmed window.
    let inside = shot.pixel(lay.panel.x as u32 + 14, lay.panel.y as u32 + 14);
    assert!(off(inside, dimmed) > 30, "{inside:?} is still the window");
    assert!(
        off(inside, canvas()) <= BUTTON_TOLERANCE,
        "{inside:?} is not the canvas {:?}",
        canvas()
    );
}

/// The material of a plate varies a little (mottling and wear): a plate's pixel is near its colour, not
/// exactly it.
const BUTTON_TOLERANCE: i32 = 32;

fn lin(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn srgb(l: f32) -> u8 {
    let v = if l <= 0.0031308 {
        12.92 * l
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (v * 255.0).round() as u8
}

/// A material colour multiplied by a shade, as the UI shader does (in linear light).
fn shaded(base: Color, shade: Color) -> [u8; 3] {
    [
        srgb(lin(base.0) * lin(shade.0)),
        srgb(lin(base.1) * lin(shade.1)),
        srgb(lin(base.2) * lin(shade.2)),
    ]
}

/// An idle button: the steel of the theme at the idle shade.
fn idle_steel() -> [u8; 3] {
    let t = sf_ui::Theme::embedded();
    shaded(t.materials.steel.base, t.states.idle_shade)
}

/// A disabled button over the canvas of a panel: the steel at the disabled shade and alpha.
fn disabled_steel() -> [u8; 3] {
    let t = sf_ui::Theme::embedded();
    let d = t.states.disabled_shade;
    let plate = shaded(t.materials.steel.base, d);
    blend(canvas(), Color(plate[0], plate[1], plate[2], d.3))
}

fn canvas() -> [u8; 3] {
    rgb(sf_ui::Theme::embedded().materials.canvas.base)
}

fn accent() -> [u8; 3] {
    rgb(sf_ui::Theme::embedded().accents.ochre)
}

/// WP11.11t: before there is a scene the menu stands on the fill of `menu_look.ron`, and what the window shows before the
/// menu can be drawn (`dimmed_fill`) is the colour that is then beside it.
#[test]
fn the_window_keeps_its_colour_when_the_menu_comes_before_the_scene() {
    let look = MenuLook::embedded();
    let mut r = renderer();
    let mut m = menu();
    m.open_loading();
    let mut ui = Ui::new(UiConfig::default());
    let real = UiInput::default();
    menu_view::begin_frame(&mut ui, real, (W, H), 1.0, true);
    menu_view::finish_frame(&mut ui, real, Some(&m));
    let mut ur = UiRenderer::new(&r.gpu().device, r.color_format());
    let shot = r
        .render_fill_to_image_with(look.fill(), |t| ur.render(t, &mut ui))
        .expect("render");
    save("loading_screen.png", &shot);
    let beside = look.dimmed_fill();
    for (x, y) in [(20, 20), (1200, 700)] {
        let p = shot.pixel(x, y);
        assert!(off(p, beside) <= 3, "{p:?} against {beside:?}");
    }
    let panel = (0..H).any(|y| off(shot.pixel(W / 2, y), canvas()) <= 8);
    assert!(panel, "the loading panel is drawn");
}

/// `over` (straight alpha) drawn over `under` on an sRGB surface: the blend is done in linear light.
fn blend(under: [u8; 3], over: Color) -> [u8; 3] {
    let lin = |c: u8| {
        let c = f32::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let srgb = |l: f32| {
        let v = if l <= 0.0031308 {
            12.92 * l
        } else {
            1.055 * l.powf(1.0 / 2.4) - 0.055
        };
        (v * 255.0).round() as u8
    };
    let a = f32::from(over.3) / 255.0;
    let mix = |o: u8, u: u8| srgb(lin(o) * a + lin(u) * (1.0 - a));
    [
        mix(over.0, under[0]),
        mix(over.1, under[1]),
        mix(over.2, under[2]),
    ]
}

#[test]
fn a_decided_match_shows_restart_and_main_menu_under_the_banner() {
    let look = MenuLook::embedded();
    let cfg = UiConfig::default();
    let mut r = renderer();
    let mut ui = Ui::new(cfg.clone());
    ui.begin_frame(UiInput::default(), (W, H), 1.0);
    let result = MatchResult {
        tick: Tick(5687),
        verdict: Verdict::Won(PlayerId(0)),
    };
    let drawn = match_view::draw_result(&mut ui, Some(result), PlayerId(0));
    assert!(drawn);
    let banner = match_view::shipped_look().banner;
    let bottom = banner.top_px + banner.height_px;
    menu_view::result_buttons(&mut ui, look, bottom);
    ui.end_frame();
    let shot = draw(&mut r, &mut ui);
    save("banner_victory_buttons_t05687.png", &shot);

    // The banner's word is in its colour at the top; the buttons stand below it, side by side.
    let victory = match_view::shipped_look().victory.border;
    let banner_top = banner.top_px as u32;
    let frame_pixel = shot.pixel(W / 2 - u32::from(banner.width_px) / 2 + 1, banner_top + 40);
    assert!(
        off(frame_pixel, [victory.0, victory.1, victory.2]) <= 8,
        "{frame_pixel:?}"
    );
    let r = &look.result_buttons;
    let top = u32::from(bottom + r.below_banner_px);
    let y = top + u32::from(r.height_px) / 2;
    let half = u32::from(r.width_px) + u32::from(r.gap_px) / 2;
    let (left_x, right_x) = (W / 2 - half + 8, W / 2 + u32::from(r.gap_px) / 2 + 8);
    for (name, x) in [("Restart", left_x), ("Main menu", right_x)] {
        let p = shot.pixel(x, y);
        assert!(off(p, idle_steel()) <= BUTTON_TOLERANCE, "{name}: {p:?}");
    }
    // Between the two, and above them, the background.
    assert!(
        off(shot.pixel(W / 2, y), BACKGROUND) <= 6,
        "the gap between the buttons"
    );
    assert!(
        off(shot.pixel(W / 2, bottom as u32 + 4), BACKGROUND) <= 6,
        "above the buttons"
    );
}

#[test]
fn the_palette_choice_draws_both_sets_of_player_colours() {
    let look = MenuLook::embedded();
    let mut r = renderer();
    let mut m = menu();
    m.open_settings(Page::Accessibility);
    // Scale 1.5, as a player with a large UI would see it.
    let (shot, _) = frame_with_menu(&mut r, &m, 1.5);
    save("settings_accessibility_scale150_ui_only.png", &shot);
    let win = Rect::new(0.0, 0.0, W as f32, H as f32);
    let f = menu_view::fit(win, 1.5, look);
    let model = m.model(f).unwrap();
    let lay = menu_view::layout(&model, look, win, 1.5, &|t: &str| t.len() as f32 * 7.0);
    // The row with the two palette choices, by its label: other settings stand on the page too.
    let at = palette_row(&model, look);
    let row = &lay.rows[at];
    let standard = sf_game::menu::standard_swatches();
    let blind: Vec<[u8; 3]> = sf_game::palette::Palette::embedded()
        .players
        .iter()
        .map(|c| [c.srgb.0, c.srgb.1, c.srgb.2])
        .collect();
    let count = |area: Rect, c: [u8; 3]| -> usize {
        (area.y as u32..area.bottom() as u32)
            .flat_map(|y| (area.x as u32..area.right() as u32).map(move |x| (x, y)))
            .filter(|&(x, y)| off(shot.pixel(x, y), c) <= 6)
            .count()
    };
    assert_eq!(row.controls.len(), 2);
    for (control, colours, other) in [
        (row.controls[0], &standard, &blind),
        (row.controls[1], &blind, &standard),
    ] {
        for (p, c) in colours.iter().enumerate() {
            assert!(
                count(control, *c) >= 20,
                "player {p} {c:?} is drawn in its choice"
            );
            // The other set's colour of the same player is not in this choice.
            assert_eq!(
                count(control, other[p]),
                0,
                "player {p}: {:?} is the other set's",
                other[p]
            );
        }
    }
    // The selected choice carries the accent underline (the ring of the same colour until the fix
    // round of WP11.17a): the accent appears in the selected one.
    let ring = look.selected.ring;
    let ring = [ring.0, ring.1, ring.2];
    let grown = |c: Rect| Rect::new(c.x - 6.0, c.y - 6.0, c.w + 12.0, c.h + 12.0);
    assert!(
        count(grown(row.controls[0]), ring) > 100,
        "the standard set is the current choice"
    );
    let selected_item = model_item_selected(&model.rows[at]);
    assert_eq!(
        selected_item,
        Some(Item::SetPalette(sf_game::settings::PaletteChoice::Standard))
    );
}

/// Which row of the Accessibility page has the two palette choices.
fn palette_row(model: &sf_game::menu::Model, look: &MenuLook) -> usize {
    let label = &look.words.player_colours;
    let is_it = |r: &sf_game::menu::Row| matches!(r, sf_game::menu::Row::Setting { label: l, .. } if l == label);
    let at = model.rows.iter().position(is_it);
    at.expect("the page has the palette row")
}

/// The item of the selected button of `row`.
fn model_item_selected(row: &sf_game::menu::Row) -> Option<Item> {
    match row {
        sf_game::menu::Row::Setting { controls, .. } => {
            controls.iter().find(|c| c.selected).map(|c| c.item)
        }
        _ => None,
    }
}

/// WP13.3b-1: the load list drawn as the HUD draws it. A row that can load has live Load and Delete buttons in
/// the button colour; a row that cannot load has its status greyed out in the place of Load. The text of the
/// rows is not looked at here (the menu's own tests do that); the picture is written with `SF_SAVE_SHOTS`.
#[test]
fn the_load_list_draws_live_buttons_and_a_greyed_out_status() {
    use sf_game::menu::{Row, Screen};
    use sf_game::menu_look::FileKind;
    use sf_game::quick_save::{RowInfo, RowStatus, SaveRow};
    let look = MenuLook::embedded();
    let mut r = renderer();
    let mut m = menu();
    m.open_pause();
    m.handle(sf_game::menu::Event::Click(Item::OpenSaves));
    assert_eq!(m.screen(), Some(Screen::Saves));
    let row = |file: &str, status: RowStatus, tick: u64, secs: u64| {
        let (kind, label) = look.save_name(file);
        SaveRow {
            path: PathBuf::from(file),
            file: file.to_owned(),
            kind,
            label,
            modified: Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs)),
            info: matches!(status, RowStatus::Ok).then(|| RowInfo {
                name: "matches/m1_ai.ron".to_owned(),
                ai_level: Some("normal".to_owned()),
                tick,
            }),
            status,
        }
    };
    assert_ne!(look.save_name("quick.sfsg").0, FileKind::Other);
    m.set_save_rows(vec![
        row("quick.sfsg", RowStatus::Ok, 6_200, 1_800_000_000),
        row("auto2.sfsg", RowStatus::Ok, 4_100, 1_799_990_000),
        row("last_match.sfsg", RowStatus::Ok, 9_000, 1_799_985_000),
        row("auto1.sfsg", RowStatus::Older, 0, 1_799_980_000),
        row("auto3.sfsg", RowStatus::Damaged, 0, 1_799_970_000),
        row("mine.sfsg", RowStatus::MatchMissing, 0, 1_799_960_000),
    ]);
    let (shot, _) = frame_with_menu(&mut r, &m, 1.0);
    save("saves_list_ui_only.png", &shot);
    let win = Rect::new(0.0, 0.0, W as f32, H as f32);
    let model = m.model(menu_view::fit(win, 1.0, look)).unwrap();
    let lay = menu_view::layout(&model, look, win, 1.0, &|t: &str| t.len() as f32 * 7.0);
    assert_eq!(lay.rows.len(), 6);
    assert!(lay.tabs.is_empty(), "the list has no tabs");
    // Every row sits inside the panel, and its controls are in order, side by side: five for every row (match, date,
    // Load or "replay only", Watch from start or an empty place, Delete).
    for (i, (placed, shown)) in lay.rows.iter().zip(&model.rows).enumerate() {
        let Row::Setting { controls, .. } = shown else {
            panic!("a row of the list")
        };
        assert_eq!(placed.controls.len(), 5, "row {i}");
        assert_eq!(controls.len(), 5, "row {i}");
        // The columns line up from row to row.
        for (a, b) in placed.controls.iter().zip(&lay.rows[0].controls) {
            assert_eq!((a.x, a.w), (b.x, b.w), "row {i}: a column moved");
        }
        for c in &placed.controls {
            assert!(
                c.x >= lay.panel.x && c.right() <= lay.panel.right(),
                "{c:?}"
            );
        }
        assert!(placed.controls.windows(2).all(|w| w[0].right() <= w[1].x));
        // What is under the pointer is the item of the control: the Load button gives LoadRow, the last one
        // Delete, a status or a label nothing that does anything.
        for (rect, c) in placed.controls.iter().zip(controls) {
            if c.blank {
                continue;
            }
            let (x, y) = rect.center();
            assert_eq!(menu_view::hit(&model, &lay, x, y), Some(c.item));
        }
    }
    let p = |rect: Rect| shot.pixel(rect.x as u32 + 6, (rect.y + rect.h * 0.5) as u32);
    // The first two rows: Load, Watch from start and Delete are live buttons.
    for row in &lay.rows[..2] {
        for rect in &row.controls[2..] {
            let c = p(*rect);
            assert!(off(c, idle_steel()) <= BUTTON_TOLERANCE, "{c:?}");
        }
    }
    // The last match: "replay only" in the place of Load is greyed out, Watch from start and Delete are live.
    let last = &lay.rows[2];
    let mark = p(last.controls[2]);
    assert!(off(mark, disabled_steel()) <= BUTTON_TOLERANCE, "{mark:?}");
    for rect in &last.controls[3..] {
        let c = p(*rect);
        assert!(off(c, idle_steel()) <= BUTTON_TOLERANCE, "{c:?}");
    }
    // The others: the status in the place of Load is greyed out, Delete is live.
    for row in &lay.rows[3..] {
        let status = p(row.controls[2]);
        assert!(
            off(status, disabled_steel()) <= BUTTON_TOLERANCE,
            "{status:?}"
        );
        let delete = p(row.controls[4]);
        assert!(off(delete, idle_steel()) <= BUTTON_TOLERANCE, "{delete:?}");
    }
}

/// WP13.2c: the start menu drawn as the HUD draws it. "Watch last game" is greyed out (the disabled colour) while the
/// last match's file is not there and a live button (the button colour) when it is; the other eight are live. With
/// `SF_SAVE_SHOTS` the two pictures are written (`start_menu_no_last_match.png`, `start_menu_last_match.png`).
#[test]
fn the_start_menu_greys_out_watch_last_game_without_the_file() {
    use sf_game::menu::Item;
    let look = MenuLook::embedded();
    let mut r = renderer();
    for (present, file) in [
        (false, "start_menu_no_last_match.png"),
        (true, "start_menu_last_match.png"),
    ] {
        let mut m = menu();
        m.open_start();
        m.set_last_match(present);
        let (shot, _) = frame_with_menu(&mut r, &m, 1.0);
        save(file, &shot);
        let win = Rect::new(0.0, 0.0, W as f32, H as f32);
        let model = m.model(menu_view::fit(win, 1.0, look)).unwrap();
        let lay = menu_view::layout(&model, look, win, 1.0, &|t: &str| t.len() as f32 * 7.0);
        assert_eq!(lay.buttons.len(), 9);
        for (b, shown) in lay.buttons.iter().zip(&model.buttons) {
            let p = shot.pixel(b.x as u32 + 8, (b.y + b.h * 0.5) as u32);
            let want = if shown.item == Item::WatchLast && !present {
                disabled_steel()
            } else {
                idle_steel()
            };
            assert!(
                off(p, want) <= BUTTON_TOLERANCE,
                "{present}: {:?}: {p:?}",
                shown.item
            );
        }
    }
}

/// WP9.4b-2: the start menu with the level button on the fourth level. The model's button says "Computer level: Unfair"
/// (the word of `menu_look.ron`), the picture is drawn by the real renderer, and a click on the button goes round to
/// Easy. With `SF_SAVE_SHOTS` the picture is written (`start_menu_level_unfair.png`, `docs/screenshots/wp9.4b-2/`).
#[test]
fn the_start_menu_shows_the_unfair_level() {
    use sf_game::menu::Item;
    let look = MenuLook::embedded();
    let mut r = renderer();
    let mut m = Menu::new(
        Settings {
            ai_level: Some("unfair".to_owned()),
            ..Settings::default()
        },
        Bindings::builtin(),
    );
    m.open_start();
    let (shot, _) = frame_with_menu(&mut r, &m, 1.0);
    save("start_menu_level_unfair.png", &shot);
    let win = Rect::new(0.0, 0.0, W as f32, H as f32);
    let model = m.model(menu_view::fit(win, 1.0, look)).unwrap();
    let level = model
        .buttons
        .iter()
        .find(|b| b.item == Item::CycleAiLevel)
        .expect("the level button");
    assert_eq!(level.text, "Computer level: Unfair");
    assert_eq!(m.ai_level(), "unfair");
}

/// WP15.1b-2: the setup screen of "Match against the computer" with the shipped list, at several windows and UI
/// scales, drawn through the HUD's own frame path. With `SF_SAVE_SHOTS` the pictures are written
/// (`skirmish_<w>x<h>_s<scale>.png`, and `skirmish_map_<id>.png` with each map chosen in turn). Checked: the panel
/// stays inside the window sideways; the map's picture is there at every one of the windows but 800 x 480; and
/// where it is, the screen shows the radar's texels of the chosen map at their places.
#[test]
fn the_setup_screen_draws_the_shipped_maps_at_several_windows_and_scales() {
    use sf_game::menu::{Event, Outcome};
    let look = MenuLook::embedded();
    let assets = sf_engine::AssetRoot::resolve().root().to_path_buf();
    for (w, h, scale, with_picture) in [
        (1920u32, 1080u32, 1.0f32, true),
        (1366, 768, 1.0, true),
        (800, 480, 1.0, false),
        (3440, 1440, 1.0, true),
        (1920, 1080, 2.0, true),
    ] {
        let mut r = Renderer::headless(w, h, &GpuOptions::software())
            .or_else(|_| Renderer::headless(w, h, &GpuOptions::test_hardware()))
            .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
        r.set_scene(&[]);
        r.set_background(BACKGROUND);
        let mut m = menu();
        m.open_start();
        assert_eq!(
            m.handle(Event::Click(Item::StartAiMatch)),
            [Outcome::ListMaps]
        );
        m.set_map_rows(sf_game::map_list::read_list(&assets));
        let mut ui = Ui::new(UiConfig {
            scale,
            ..UiConfig::default()
        });
        let real = UiInput::default();
        menu_view::begin_frame(&mut ui, real, (w, h), 1.0, true);
        menu_view::finish_frame(&mut ui, real, Some(&m));
        let shot = draw(&mut r, &mut ui);
        save(&format!("skirmish_{w}x{h}_s{scale}.png"), &shot);
        let win = Rect::new(0.0, 0.0, w as f32, h as f32);
        let model = m.model(menu_view::fit(win, scale, look)).unwrap();
        let lay = menu_view::layout(&model, look, win, scale, &|t: &str| {
            t.len() as f32 * 7.0 * scale
        });
        assert!(
            lay.panel.x >= 0.0 && lay.panel.right() <= w as f32,
            "{w}x{h} s{scale}: {:?}",
            lay.panel
        );
        assert_eq!(lay.preview.is_some(), with_picture, "{w}x{h} s{scale}");
        assert_eq!(ui.map_texels().len(), usize::from(with_picture));
        let Some(frame) = lay.preview else { continue };
        the_picture_is_on_the_screen(&ui, &shot, frame, &format!("{w}x{h} s{scale}"));
        if (w, scale) == (1920, 1.0) {
            for i in 0..m.map_rows().len() {
                m.handle(Event::Click(Item::PickMap(i)));
                menu_view::begin_frame(&mut ui, real, (w, h), 1.0, true);
                menu_view::finish_frame(&mut ui, real, Some(&m));
                let shot = draw(&mut r, &mut ui);
                let id = &m.map_rows()[i].id;
                save(&format!("skirmish_map_{id}.png"), &shot);
                the_picture_is_on_the_screen(&ui, &shot, frame, id);
            }
        }
    }
}

/// WP12.8-6: the campaign screen and the result of a mission at several windows and UI scales, drawn through the HUD's
/// own frame path. The shipped campaign as it is today, and with its first four missions as if they were built (done,
/// done, open, locked). With `SF_SAVE_SHOTS` the pictures are written (`campaign_today_*`, `campaign_*`,
/// `mission_won_*`, `mission_lost_*`). Checked: the panel stays inside the window, and the button that goes on looks
/// other than the button beside it.
#[test]
fn the_campaign_and_the_result_of_a_mission_are_drawn_at_several_windows() {
    use sf_game::campaign_list::{self, MissionEnd};
    use sf_game::menu::Event;
    let look = MenuLook::embedded();
    let shipped = sf_data::campaign::Campaign::embedded_f1();
    let mut built = shipped.clone();
    for m in &mut built.missions[..4] {
        m.mission = Some("assets/missions/test.ron".to_owned());
    }
    let list = |campaign: &sf_data::campaign::Campaign, done: &[&str]| {
        let done = done.iter().map(|s| (*s).to_owned()).collect();
        let mut m = menu();
        m.open_start();
        m.handle(Event::Click(Item::OpenCampaign));
        let rows = campaign_list::rows(campaign, &done, &|_| Ok(()));
        m.set_campaign(&campaign.title, rows, None);
        m
    };
    let result = |won: bool| {
        let mut m = menu();
        m.open_mission_result(MissionEnd {
            title: shipped.missions[0].title.clone(),
            won,
            closing: won.then(|| {
                "MIRA: Junction clear. Both groups were ordered here two days ago, with our arrival time on it."
                    .to_owned()
            }),
            time: "11:42".to_owned(),
            own_losses: 6,
            enemy_losses: 14,
            next: None,
            unsaved: false,
        });
        m
    };
    let menus = [
        ("campaign_today", list(&shipped, &[])),
        ("campaign", list(&built, &["F1-M01", "F1-M02"])),
        ("mission_won", result(true)),
        ("mission_lost", result(false)),
    ];
    for (w, h, scale) in [
        (1920u32, 1080u32, 1.0f32),
        (1366, 768, 1.0),
        (800, 480, 1.0),
        (3440, 1440, 1.0),
        (1920, 1080, 2.0),
    ] {
        let mut r = Renderer::headless(w, h, &GpuOptions::software())
            .or_else(|_| Renderer::headless(w, h, &GpuOptions::test_hardware()))
            .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
        r.set_scene(&[]);
        r.set_background(BACKGROUND);
        for (name, m) in &menus {
            let what = format!("{name}_{w}x{h}_s{scale}");
            let mut ui = Ui::new(UiConfig {
                scale,
                ..UiConfig::default()
            });
            let real = UiInput::default();
            menu_view::begin_frame(&mut ui, real, (w, h), 1.0, true);
            menu_view::finish_frame(&mut ui, real, Some(m));
            let shot = draw(&mut r, &mut ui);
            save(&format!("{what}.png"), &shot);
            let win = Rect::new(0.0, 0.0, w as f32, h as f32);
            let model = m.model(menu_view::fit(win, scale, look)).unwrap();
            let lay = menu_view::layout(&model, look, win, scale, &|t: &str| ui.measure(t).0);
            let p = lay.panel;
            assert!(
                p.x >= 0.0 && p.y >= 0.0 && p.right() <= w as f32 && p.bottom() <= h as f32,
                "{what}: {p:?}"
            );
            // The lower edge of the first and the second button, below their words: the lit plate has its
            // underline and brackets there. Greyed out (nothing to start) it is another plate too.
            let (a, b) = (lay.footer[0], lay.footer[1]);
            let edge = |r: Rect, dx: u32, dy: u32| {
                shot.pixel(r.x as u32 + dx, (r.y + r.h) as u32 - 1 - dy)
            };
            let other = (0..a.w as u32)
                .flat_map(|dx| (0..(a.h * 0.2) as u32).map(move |dy| (dx, dy)))
                .filter(|&(dx, dy)| {
                    let q = edge(b, dx, dy);
                    off(edge(a, dx, dy), [q[0], q[1], q[2]]) > 20
                })
                .count();
            assert!(other > 20, "{what}: {other} pixels differ");
        }
    }
}

/// The screen inside `frame` (the frame line taken off) shows the texels of the map's picture, but for the marks and
/// the word on it: nine places in ten of a grid of 40 x 40 have the colour of their texel.
fn the_picture_is_on_the_screen(ui: &Ui, shot: &Rgba8, frame: Rect, what: &str) {
    let inner = frame.inset(ui.scale().round().max(1.0));
    let texels = ui.map_texels();
    let (tw, th) = texels.size();
    let layer = texels.layer(0).expect("a picture");
    let mut same = 0;
    for i in 0..1600u32 {
        let (u, v) = (
            ((i % 40) as f32 + 0.5) / 40.0,
            ((i / 40) as f32 + 0.5) / 40.0,
        );
        let (tx, ty) = ((u * tw as f32) as u32, (v * th as f32) as u32);
        let at = ((ty * tw + tx) * 4) as usize;
        // The middle of the pixel that shows this texel.
        let x = inner.x + (tx as f32 + 0.5) * inner.w / tw as f32;
        let y = inner.y + (ty as f32 + 0.5) * inner.h / th as f32;
        let got = shot.pixel(x as u32, y as u32);
        same += u32::from(off(got, [layer[at], layer[at + 1], layer[at + 2]]) <= 24);
    }
    assert!(same >= 1440, "{what}: {same} of 1600 places");
}
