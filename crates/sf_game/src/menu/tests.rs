use sf_engine::input::Trigger;

use super::*;
use crate::map_list::{broken_row, fake_row};
use crate::settings::PaletteChoice;

fn menu() -> Menu {
    Menu::new(Settings::default(), Bindings::builtin())
}

fn fit() -> Fit {
    Fit {
        rows: 12,
        columns: 2,
    }
}

fn model(m: &Menu) -> Model {
    m.model(fit()).expect("a menu is open")
}

fn texts(controls: &[Control]) -> Vec<&str> {
    controls.iter().map(|c| c.text.as_str()).collect()
}

fn items(controls: &[Control]) -> Vec<Item> {
    controls.iter().map(|c| c.item).collect()
}

/// The controls of the setting row with this label.
fn row<'a>(model: &'a Model, label: &str) -> &'a [Control] {
    model
        .rows
        .iter()
        .find_map(|r| match r {
            Row::Setting { label: l, controls } if l == label => Some(controls.as_slice()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no row {label:?}"))
}

fn click(m: &mut Menu, item: Item) -> Vec<Outcome> {
    m.handle(Event::Click(item))
}

#[test]
fn the_start_menu_offers_the_campaign_the_matches_the_ai_level_sandbox_settings_and_quit_in_that_order()
 {
    let mut m = menu();
    assert!(!m.is_open() && m.model(fit()).is_none());
    m.open_start();
    let model = model(&m);
    assert_eq!(model.kind, Kind::Buttons);
    assert_eq!(model.title, "Staalfront");
    assert_eq!(
        texts(&model.buttons),
        [
            "Campaign",
            "Match",
            "Match against the computer",
            "Computer level: Normal",
            "Sandbox",
            "Load game",
            "Watch last game",
            "Settings",
            "Quit"
        ]
    );
    assert_eq!(
        items(&model.buttons),
        [
            Item::OpenCampaign,
            Item::StartMatch,
            Item::StartAiMatch,
            Item::CycleAiLevel,
            Item::StartSandbox,
            Item::OpenSaves,
            Item::WatchLast,
            Item::OpenSettings,
            Item::Quit
        ]
    );
}

#[test]
fn the_pause_menu_offers_resume_saving_restart_settings_main_menu_and_quit() {
    let mut m = menu();
    assert_eq!(m.open_pause(), [Outcome::Paused]);
    let model = model(&m);
    assert_eq!(model.title, "Paused");
    assert_eq!(
        texts(&model.buttons),
        [
            "Resume",
            "Quick save",
            "Load game",
            "Restart",
            "Settings",
            "Main menu",
            "Quit"
        ]
    );
    assert_eq!(
        items(&model.buttons),
        [
            Item::Resume,
            Item::QuickSave,
            Item::OpenSaves,
            Item::Restart,
            Item::OpenSettings,
            Item::MainMenu,
            Item::Quit
        ]
    );
    // Opening it again changes nothing, and does not hold the sim a second time.
    assert!(m.open_pause().is_empty());
    assert_eq!(m.stack(), [Screen::Pause]);
}

#[test]
fn esc_closes_the_pause_menu_and_lets_the_game_go_on() {
    let mut m = menu();
    m.open_pause();
    assert_eq!(m.handle(Event::Escape), [Outcome::Resumed]);
    assert!(!m.is_open());
    // With nothing open Esc is not the menu's (the game opens the pause menu).
    assert!(m.handle(Event::Escape).is_empty());
}

#[test]
fn esc_goes_back_one_screen_at_a_time_and_the_start_menu_stays() {
    let mut m = menu();
    m.open_pause();
    click(&mut m, Item::OpenSettings);
    assert_eq!(m.stack(), [Screen::Pause, Screen::Settings(Page::Keys)]);
    // Back from the settings is the pause menu, not the game.
    assert!(m.handle(Event::Escape).is_empty());
    assert_eq!(m.stack(), [Screen::Pause]);
    assert_eq!(m.handle(Event::Escape), [Outcome::Resumed]);

    m.open_start();
    assert!(
        m.handle(Event::Escape).is_empty(),
        "nothing under the start menu"
    );
    assert_eq!(m.stack(), [Screen::Start]);
    click(&mut m, Item::OpenSettings);
    assert!(m.handle(Event::Escape).is_empty());
    assert_eq!(m.stack(), [Screen::Start]);
}

#[test]
fn the_back_button_leaves_the_settings_even_while_a_key_is_awaited() {
    let mut m = menu();
    m.open_pause();
    click(&mut m, Item::OpenSettings);
    click(&mut m, Item::Rebind(Action::OrderStop));
    assert_eq!(m.capturing(), Some(Action::OrderStop));
    click(&mut m, Item::Back);
    assert_eq!(m.stack(), [Screen::Pause]);
    assert_eq!(m.capturing(), None);
}

#[test]
fn every_button_of_the_pause_and_start_menus_does_what_it_says() {
    let outcome = |start: bool, item: Item| {
        let mut m = menu();
        if start {
            m.open_start();
        } else {
            m.open_pause();
        }
        let out = click(&mut m, item);
        (out, m.stack().to_vec())
    };
    assert_eq!(
        outcome(false, Item::Resume),
        (vec![Outcome::Resumed], vec![])
    );
    assert_eq!(
        outcome(false, Item::Restart),
        (vec![Outcome::Restart], vec![])
    );
    assert_eq!(
        outcome(false, Item::MainMenu),
        (vec![Outcome::MainMenu], vec![Screen::Start])
    );
    assert_eq!(
        outcome(false, Item::Quit),
        (vec![Outcome::Quit], vec![Screen::Pause])
    );
    assert_eq!(
        outcome(true, Item::OpenCampaign),
        (
            vec![Outcome::ListCampaign],
            vec![Screen::Start, Screen::Campaign]
        )
    );
    assert_eq!(
        outcome(true, Item::StartMatch),
        (vec![Outcome::StartMatch], vec![])
    );
    assert_eq!(
        outcome(true, Item::StartAiMatch),
        (
            vec![Outcome::ListMaps],
            vec![Screen::Start, Screen::Skirmish]
        )
    );
    assert_eq!(
        outcome(true, Item::StartSandbox),
        (vec![Outcome::StartSandbox], vec![])
    );
    assert_eq!(
        outcome(true, Item::Quit),
        (vec![Outcome::Quit], vec![Screen::Start])
    );
}

/// The buttons under the banner of a decided match work with no menu open; nothing else does.
#[test]
fn with_no_menu_open_only_restart_and_main_menu_answer() {
    let mut m = menu();
    assert_eq!(click(&mut m, Item::Restart), [Outcome::Restart]);
    assert!(!m.is_open());
    assert_eq!(click(&mut m, Item::MainMenu), [Outcome::MainMenu]);
    assert_eq!(m.stack(), [Screen::Start]);
    let mut m = menu();
    for item in [
        Item::Resume,
        Item::Quit,
        Item::OpenCampaign,
        Item::StartMission,
        Item::NextMission,
        Item::StartMatch,
        Item::StartAiMatch,
        Item::CycleAiLevel,
        Item::StartSandbox,
        Item::OpenSettings,
        Item::SetVsync(false),
        Item::Rebind(Action::OrderStop),
        Item::ResetAllKeys,
    ] {
        assert!(click(&mut m, item).is_empty(), "{item:?}");
    }
    assert_eq!(*m.settings(), Settings::default());
    assert!(!m.is_open() && m.capturing().is_none());
}

#[test]
fn the_tabs_switch_the_page_and_the_sound_page_has_its_controls() {
    let mut m = menu();
    m.open_start();
    click(&mut m, Item::OpenSettings);
    let model0 = model(&m);
    assert_eq!(
        texts(&model0.tabs),
        ["Keys", "Graphics", "Accessibility", "Sound"]
    );
    assert_eq!(
        model0.tabs.iter().map(|t| t.selected).collect::<Vec<_>>(),
        [true, false, false, false]
    );
    click(&mut m, Item::Page(Page::Sound));
    assert_eq!(m.screen(), Some(Screen::Settings(Page::Sound)));
    let sound = model(&m);
    assert!(sound.tabs[3].selected);
    assert!(matches!(&sound.rows[0], Row::Heading(h) if h == "Volume"));
    // Four volumes, in this order, each with the shipped audio.ron value; the test button is on all
    // but the music.
    let shown = |label: &str| texts(row(&sound, label)).join(" ");
    assert_eq!(shown("Master"), "- 100% + Test");
    assert_eq!(shown("Music"), "- 60% + ");
    // The music row keeps the place of the test button, empty and dead, so it lines up.
    let music = row(&sound, "Music");
    assert_eq!(music.len(), 4);
    assert!(
        music[3].blank && !music[3].enabled && music[3].weight == row(&sound, "Master")[3].weight
    );
    assert_eq!(shown("Effects"), "- 100% + Test");
    assert_eq!(shown("Unit voices"), "- 100% + Test");
    assert!(
        sound
            .rows
            .iter()
            .any(|r| matches!(r, Row::Heading(h) if h == "Original Red Alert audio"))
    );
    assert_eq!(texts(row(&sound, "Use original audio")), ["On", "Off"]);
    assert_eq!(items(&sound.footer), [Item::Back]);
    // A click on a tab on the start menu (no settings open) does nothing to the stack.
    m.handle(Event::Escape);
    assert_eq!(m.stack(), [Screen::Start]);
    click(&mut m, Item::Page(Page::Graphics));
    assert_eq!(m.stack(), [Screen::Start]);
}

/// A menu on the sound page.
fn sound_menu() -> Menu {
    let mut m = menu();
    m.open_settings(Page::Sound);
    m
}

#[test]
fn the_default_of_every_slider_is_the_value_of_audio_ron() {
    let config = sf_audio::AudioConfig::embedded();
    let now = menu().sound_now();
    assert_eq!(now.mix.master, config.mix.master_volume);
    assert_eq!(now.mix.music, config.mix.music_volume);
    assert_eq!(now.mix.effects, config.mix.sfx_volume);
    assert_eq!(now.mix.voices, config.mix.voice());
    // A different file on disk: the page shows that file's numbers until the player chooses.
    let mut other = config.clone();
    other.mix.music_volume = 0.35;
    other.mix.sfx_volume = 0.5;
    other.mix.voice_volume = None;
    let mut m = sound_menu();
    m.set_sound_base(crate::settings::SoundBase::from_config(&other), None);
    let sound = model(&m);
    assert_eq!(texts(row(&sound, "Music"))[1], "35%");
    assert_eq!(texts(row(&sound, "Effects"))[1], "50%");
    assert_eq!(
        texts(row(&sound, "Unit voices"))[1],
        "50%",
        "the voices follow the effects"
    );
}

#[test]
fn a_slider_steps_by_five_and_each_one_sets_its_own_volume() {
    let mut m = sound_menu();
    // Master: 100 -> 95 (the "-" button), music 60 -> 65 ("+"), effects 100 -> 80 in four clicks,
    // voices 100 -> 30: distinct numbers, so a click that reached the wrong slider shows.
    let step = |m: &mut Menu, label: &str, button: usize| {
        let item = row(&model(m), label)[button].item;
        click(m, item)
    };
    assert_eq!(
        step(&mut m, "Master", 0),
        [Outcome::Changed(Change::Volume(Volume::Master))]
    );
    step(&mut m, "Music", 2);
    for _ in 0..4 {
        step(&mut m, "Effects", 0);
    }
    for _ in 0..14 {
        step(&mut m, "Unit voices", 0);
    }
    let s = &m.settings().sound;
    assert_eq!(
        (s.master, s.music, s.effects, s.voices),
        (Some(95), Some(65), Some(80), Some(30))
    );
    let now = m.sound_now();
    assert_eq!(
        (
            now.mix.master,
            now.mix.music,
            now.mix.effects,
            now.mix.voices
        ),
        (0.95, 0.65, 0.8, 0.3)
    );
    let sound = model(&m);
    assert_eq!(
        [
            &texts(row(&sound, "Master"))[1],
            &texts(row(&sound, "Music"))[1],
            &texts(row(&sound, "Effects"))[1],
            &texts(row(&sound, "Unit voices"))[1],
        ],
        [&"95%", &"65%", &"80%", &"30%"]
    );
}

#[test]
fn a_slider_stops_at_nothing_and_at_full_and_a_value_off_the_grid_steps_onto_it() {
    let mut m = sound_menu();
    // Full: "+" is dead. Nothing: "-" is dead and a click would stay at 0.
    let master = row(&model(&m), "Master").to_vec();
    assert!(!master[2].enabled && master[0].enabled);
    for _ in 0..20 {
        let item = row(&model(&m), "Master")[0].item;
        click(&mut m, item);
    }
    assert_eq!(m.settings().sound.master, Some(0));
    let master = row(&model(&m), "Master").to_vec();
    assert!(!master[0].enabled && master[2].enabled);
    // A hand-made 33 % steps to 30 and to 35.
    assert_eq!(
        (step_down(33), step_up(33), step_down(35), step_up(35)),
        (30, 35, 30, 40)
    );
    assert_eq!((step_down(0), step_up(100), step_up(98)), (0, 100, 100));
}

#[test]
fn the_test_button_plays_without_changing_a_setting_and_the_music_has_none() {
    let mut m = sound_menu();
    for which in [Volume::Master, Volume::Effects, Volume::Voices] {
        assert_eq!(
            click(&mut m, Item::TestVolume(which)),
            [Outcome::PlayTest(which)]
        );
    }
    assert_eq!(*m.settings(), Settings::default());
    // The music's place is a blank that answers nothing.
    let music = row(&model(&m), "Music").to_vec();
    assert_eq!(music.len(), 4);
    assert!(music[3].blank);
    assert!(music[..3].iter().all(|c| !c.blank));
}

#[test]
fn the_folder_hint_says_to_start_once_with_the_flag_and_click_on() {
    let m = sound_menu();
    let sound = model(&m);
    let hint = sound
        .rows
        .iter()
        .find_map(|r| match r {
            Row::Note(t) if t.contains("--ra-audio") => Some(t.as_str()),
            _ => None,
        })
        .expect("the hint");
    assert_eq!(
        hint,
        "Your own Red Alert files: nothing from them is copied, only this folder is remembered. \
         Start once with --ra-audio FOLDER and click On to remember it."
    );
}

#[test]
fn the_red_alert_switch_keeps_the_folder_and_the_command_line_gives_way_once_it_is_touched() {
    let mut m = sound_menu();
    // Nothing set: off, no folder, no status line.
    let now = m.sound_now();
    assert!(!now.ra.enabled && now.ra.path.is_empty());
    let notes = |m: &Menu| {
        model(m)
            .rows
            .iter()
            .filter_map(|r| match r {
                Row::Note(t) => Some(t.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(notes(&m).len(), 2, "folder and hint only");
    assert_eq!(notes(&m)[0], "Folder: none set");
    // On with no folder: a clear line, not an error.
    assert_eq!(
        click(&mut m, Item::SetRaAudio(true)),
        [Outcome::Changed(Change::RaAudio)]
    );
    assert_eq!(
        notes(&m).last().unwrap(),
        "Red Alert files not found: no folder is set. The game's own sounds play."
    );
    assert_eq!(m.settings().sound.ra_path, None, "no empty path is stored");
    // The folder of --ra-audio: on for this run, shown, and its path is what a click on the switch keeps.
    let mut m = sound_menu();
    m.set_sound_base(
        crate::settings::SoundBase::default(),
        Some("/games/ra".into()),
    );
    assert!(m.sound_now().ra.enabled);
    assert_eq!(notes(&m)[0], "Folder: /games/ra");
    assert_eq!(
        m.settings().sound.ra_enabled,
        None,
        "the flag is not written"
    );
    click(&mut m, Item::SetRaAudio(false));
    assert!(
        !m.sound_now().ra.enabled,
        "the player's click wins over the flag from here on"
    );
    assert_eq!(m.settings().sound.ra_enabled, Some(false));
    assert_eq!(m.settings().sound.ra_path.as_deref(), Some("/games/ra"));
    click(&mut m, Item::SetRaAudio(true));
    assert!(m.sound_now().ra.enabled);
    assert_eq!(m.sound_now().ra.path, "/games/ra");
}

#[test]
fn the_status_line_says_what_became_of_reading_the_red_alert_files() {
    let mut m = sound_menu();
    m.set_sound_base(
        crate::settings::SoundBase::default(),
        Some("/games/ra".into()),
    );
    let last = |m: &Menu| match model(m).rows.last().unwrap() {
        Row::Note(t) => t.clone(),
        other => panic!("{other:?}"),
    };
    for (ra, want) in [
        (RaLoad::Off, "Reading the Red Alert files..."),
        (RaLoad::Loading, "Reading the Red Alert files..."),
        (
            RaLoad::Ready {
                mapped: 0,
                found: 0,
            },
            "Red Alert files not found in /games/ra. The game's own sounds play.",
        ),
        (
            RaLoad::Ready {
                mapped: 7,
                found: 40,
            },
            "Red Alert audio is on: 7 game sounds use it.",
        ),
    ] {
        m.set_live(Live {
            ra,
            ..Live::default()
        });
        assert_eq!(last(&m), want, "{ra:?}");
    }
}

#[test]
fn graphics_choices_change_the_settings_and_say_what_changed() {
    let mut m = menu();
    m.open_pause();
    click(&mut m, Item::OpenSettings);
    click(&mut m, Item::Page(Page::Graphics));
    let g = model(&m);
    assert_eq!(
        texts(row(&g, "Window")),
        ["Windowed", "Borderless fullscreen"]
    );
    assert_eq!(
        texts(row(&g, "Frame cap")),
        ["Off", "30 fps", "60 fps", "120 fps", "144 fps"]
    );
    assert_eq!(texts(row(&g, "Vertical sync")), ["On", "Off"]);
    let chosen = |m: &Model, label: &str| -> Vec<bool> {
        row(m, label).iter().map(|c| c.selected).collect()
    };
    assert_eq!(chosen(&g, "Frame cap"), [true, false, false, false, false]);
    assert_eq!(chosen(&g, "Vertical sync"), [true, false]);

    assert_eq!(
        click(&mut m, Item::SetFrameCap(Some(60))),
        [Outcome::Changed(Change::FrameCap)]
    );
    assert_eq!(
        click(&mut m, Item::SetVsync(false)),
        [Outcome::Changed(Change::Vsync)]
    );
    assert_eq!(
        click(&mut m, Item::SetWindow(WindowMode::Borderless)),
        [Outcome::Changed(Change::Window)]
    );
    let s = m.settings();
    assert_eq!(
        (s.frame_cap, s.vsync, s.window),
        (Some(60), false, WindowMode::Borderless)
    );
    let g = model(&m);
    assert_eq!(chosen(&g, "Frame cap"), [false, false, true, false, false]);
    assert_eq!(chosen(&g, "Vertical sync"), [false, true]);
    // The window row shows the window as it is (F11 changes it without the settings).
    m.set_live(Live {
        fullscreen: true,
        ..Live::default()
    });
    assert_eq!(chosen(&model(&m), "Window"), [false, true]);
    m.set_live(Live {
        fullscreen: false,
        ..Live::default()
    });
    assert_eq!(chosen(&model(&m), "Window"), [true, false]);
}

#[test]
fn the_accessibility_page_sets_the_ui_scale_and_the_player_colours() {
    let mut m = menu();
    m.open_pause();
    click(&mut m, Item::OpenSettings);
    click(&mut m, Item::Page(Page::Accessibility));
    let a = model(&m);
    assert_eq!(
        texts(row(&a, "UI scale")),
        ["75%", "100%", "125%", "150%", "200%"]
    );
    assert_eq!(
        row(&a, "UI scale")
            .iter()
            .map(|c| c.selected)
            .collect::<Vec<_>>(),
        [false, true, false, false, false]
    );
    assert_eq!(
        click(&mut m, Item::SetUiScale(3)),
        [Outcome::Changed(Change::UiScale)]
    );
    assert_eq!(m.settings().ui_scale, 1.5);
    // A choice that is not there changes nothing.
    assert!(click(&mut m, Item::SetUiScale(9)).is_empty());
    assert_eq!(m.settings().ui_scale, 1.5);

    let colours = row(&a, "Player colours");
    assert_eq!(texts(colours), ["Standard", "Colour-blind safe"]);
    assert!(colours[0].selected && !colours[1].selected);
    // Each choice shows its four colours; they are the two sets, not one set twice.
    assert_eq!(colours[0].swatches.len(), 4);
    assert_eq!(colours[1].swatches.len(), 4);
    assert_eq!(colours[0].swatches[0], [214, 40, 40], "units.ron red");
    assert_eq!(
        colours[1].swatches[0],
        [213, 94, 0],
        "the second set's player 0"
    );
    assert_ne!(colours[0].swatches, colours[1].swatches);
    assert_eq!(
        click(&mut m, Item::SetPalette(PaletteChoice::ColourBlind)),
        [Outcome::Changed(Change::Palette)]
    );
    assert_eq!(m.settings().palette, PaletteChoice::ColourBlind);
    let colours = model(&m);
    let colours = row(&colours, "Player colours");
    assert!(!colours[0].selected && colours[1].selected);
}

/// The rows of the accessibility page in their order: a new one goes last, so no row above it moves. "HUD
/// position" sets `hud_edges` (WP11.17i part two), "Reduce motion" sets `reduce_motion` (WP11.17m-3).
#[test]
fn the_accessibility_page_has_its_rows_in_order_and_they_set_the_settings() {
    let mut m = menu();
    m.open_pause();
    click(&mut m, Item::OpenSettings);
    click(&mut m, Item::Page(Page::Accessibility));
    let a = model(&m);
    let labels: Vec<&str> = a
        .rows
        .iter()
        .filter_map(|r| match r {
            Row::Setting { label, .. } => Some(label.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        labels,
        [
            "UI scale",
            "Player colours",
            "HUD position",
            "Reduce motion"
        ]
    );
    let hud = row(&a, "HUD position");
    assert_eq!(texts(hud), ["Centred", "Screen edges"]);
    assert!(hud[0].selected && !hud[1].selected);
    assert_eq!(
        click(&mut m, Item::SetHudEdges(true)),
        [Outcome::Changed(Change::HudEdges)]
    );
    assert!(m.settings().hud_edges);
    let a = model(&m);
    let hud = row(&a, "HUD position");
    assert!(!hud[0].selected && hud[1].selected);
    click(&mut m, Item::SetHudEdges(false));
    assert!(!m.settings().hud_edges);
    let motion = row(&a, "Reduce motion");
    assert_eq!(texts(motion), ["Off", "On"]);
    assert!(motion[0].selected && !motion[1].selected);
    assert_eq!(
        click(&mut m, Item::SetReduceMotion(true)),
        [Outcome::Changed(Change::ReduceMotion)]
    );
    assert!(m.settings().reduce_motion);
    let a = model(&m);
    let motion = row(&a, "Reduce motion");
    assert!(!motion[0].selected && motion[1].selected);
    click(&mut m, Item::SetReduceMotion(false));
    assert!(!m.settings().reduce_motion);
}

/// All the rows of the key list, from every page.
fn all_key_rows(m: &mut Menu, fit: Fit) -> Vec<(String, Vec<Control>)> {
    let mut out = Vec::new();
    let mut page = 0;
    loop {
        click(m, Item::KeysPage(page));
        let model = m.model(fit).unwrap();
        for r in &model.rows {
            if let Row::Setting { label, controls } = r {
                out.push((label.clone(), controls.clone()));
            }
        }
        let pages = pages_of(&model);
        page += 1;
        if page >= pages {
            return out;
        }
    }
}

/// How many pages the footer says there are (1 when it says none).
fn pages_of(model: &Model) -> usize {
    model
        .footer
        .iter()
        .find_map(|c| {
            c.text
                .strip_prefix("Page ")?
                .split(" of ")
                .nth(1)?
                .parse()
                .ok()
        })
        .unwrap_or(1)
}

fn keys_menu() -> Menu {
    let mut m = menu();
    m.open_pause();
    click(&mut m, Item::OpenSettings);
    m
}

#[test]
fn the_key_list_shows_the_keys_of_input_ron_and_pages_through_all_of_them() {
    let mut m = keys_menu();
    // Two columns of ten rows: a page of twenty of the 49 lines.
    let ten = Fit {
        rows: 10,
        columns: 2,
    };
    let first = m.model(ten).unwrap();
    assert_eq!(first.columns, 2);
    assert_eq!(first.rows_per_column, 10);
    assert_eq!(first.rows.len(), 20);
    assert_eq!(pages_of(&first), 3);
    let page = first
        .footer
        .iter()
        .find(|c| c.text.starts_with("Page"))
        .unwrap();
    assert_eq!(page.text, "Page 1 of 3");
    let prev = first.footer.iter().find(|c| c.text == "Previous").unwrap();
    let next = first.footer.iter().find(|c| c.text == "Next").unwrap();
    assert!(!prev.enabled && next.enabled);
    assert_eq!(next.item, Item::KeysPage(1));
    click(&mut m, next.item);
    let middle = m.model(ten).unwrap();
    let (prev, next) = (
        middle.footer.iter().find(|c| c.text == "Previous").unwrap(),
        middle.footer.iter().find(|c| c.text == "Next").unwrap(),
    );
    assert!(prev.enabled && next.enabled);
    assert_eq!(prev.item, Item::KeysPage(0));
    assert_eq!(next.item, Item::KeysPage(2));
    click(&mut m, next.item);
    let second = m.model(ten).unwrap();
    let (prev, next) = (
        second.footer.iter().find(|c| c.text == "Previous").unwrap(),
        second.footer.iter().find(|c| c.text == "Next").unwrap(),
    );
    assert!(prev.enabled && !next.enabled);
    assert_eq!(prev.item, Item::KeysPage(1));
    // A page number past the end shows the last page.
    click(&mut m, Item::KeysPage(99));
    assert_eq!(m.model(ten).unwrap().rows, second.rows);

    // Every row of the list appears once, with the key `input.ron` gives it.
    let rows = all_key_rows(&mut m, ten);
    let shipped = Bindings::builtin();
    let look = m.look();
    let listed: Vec<_> = look.key_groups.iter().flat_map(|g| &g.rows).collect();
    assert_eq!(
        rows.len(),
        listed.len() + 1,
        "the rows and the fixed menu key"
    );
    for r in listed {
        let (_, controls) = rows.iter().find(|(l, _)| *l == r.label).unwrap();
        assert_eq!(controls[0].item, Item::Rebind(r.action));
        assert_eq!(
            Some(controls[0].text.clone()),
            crate::settings::primary_key_name(&shipped, r.action),
            "{}",
            r.label
        );
    }
    let (_, menu_row) = rows.iter().find(|(l, _)| l == "Menu / back").unwrap();
    assert_eq!(menu_row[0].text, "Esc");
    assert!(!menu_row[0].enabled && menu_row[0].item == Item::Noop);
    // One column that holds everything is one page, and the pager is gone.
    let tall = Fit {
        rows: 60,
        columns: 1,
    };
    let model = m.model(tall).unwrap();
    assert_eq!(
        model.rows.len(),
        51,
        "7 headings, 43 actions and the menu key"
    );
    assert_eq!(model.rows_per_column, 51, "no more room than it needs");
    assert_eq!(pages_of(&model), 1);
    assert!(model.footer.iter().all(|c| c.item != Item::KeysPage(1)));
}

/// No heading stands alone at the foot of a column, whatever the room, and nothing is lost or
/// reordered by the cutting into pages.
#[test]
fn a_heading_never_ends_a_column_and_the_pages_keep_every_row_in_order() {
    let m = keys_menu();
    let all = m.key_rows();
    let real = |rows: &[Row]| -> Vec<Row> {
        rows.iter()
            .filter(|r| !matches!(r, Row::Spacer))
            .cloned()
            .collect()
    };
    for columns in 1..=3 {
        for per_column in 2..=40 {
            let pages = paginate(&all, per_column, columns);
            let flat: Vec<Row> = pages.iter().flat_map(|p| real(p)).collect();
            assert_eq!(flat, all, "{columns} columns of {per_column}");
            for page in &pages {
                assert!(page.len() <= per_column * columns);
                for column in page.chunks(per_column) {
                    assert!(
                        !matches!(column.last(), Some(Row::Heading(_))),
                        "{columns} columns of {per_column}: a column ends in a heading"
                    );
                }
            }
        }
    }
    // One column of one row cannot avoid it, and must not loop or lose rows.
    let tiny = paginate(&all, 1, 1);
    assert_eq!(tiny.iter().map(|p| real(p).len()).sum::<usize>(), all.len());
    // The list that fits takes one page.
    assert_eq!(paginate(&all, all.len(), 1).len(), 1);
}

#[test]
fn rebinding_waits_for_a_key_takes_it_and_shows_it() {
    let mut m = keys_menu();
    assert_eq!(click(&mut m, Item::Rebind(Action::OrderStop)), []);
    assert_eq!(m.capturing(), Some(Action::OrderStop));
    let waiting = model(&m);
    assert_eq!(
        waiting.notice,
        Some(Notice {
            text: "Press the new key for Stop. Esc cancels.".into(),
            warn: true
        })
    );
    let stop = row(&waiting, "Stop");
    assert_eq!(stop[0].text, "Press a key...");
    assert!(stop[0].selected);

    assert_eq!(
        m.handle(Event::Key(KeyCode::KeyV)),
        [Outcome::Changed(Change::Keys)]
    );
    assert_eq!(m.capturing(), None);
    let done = model(&m);
    assert_eq!(row(&done, "Stop")[0].text, "V");
    assert!(row(&done, "Stop")[1].enabled, "it can be reset now");
    assert!(!row(&done, "Scatter")[1].enabled, "nothing to reset here");
    // The game sees it: the engine's bindings with the player's keys over input.ron.
    let effective = m.settings().effective_bindings(m.shipped());
    assert_eq!(
        effective.for_action(Action::OrderStop)[0].trigger,
        Trigger::Key(KeyCode::KeyV)
    );
    // A key pressed when none is awaited is not the menu's.
    assert!(m.handle(Event::Key(KeyCode::KeyZ)).is_empty());
    assert_eq!(m.settings().keys.len(), 1);
}

#[test]
fn a_key_that_is_taken_is_refused_with_the_name_of_its_action_and_the_wait_goes_on() {
    let mut m = keys_menu();
    click(&mut m, Item::Rebind(Action::OrderStop));
    // D is the pan to the right.
    assert!(m.handle(Event::Key(KeyCode::KeyD)).is_empty());
    assert_eq!(m.capturing(), Some(Action::OrderStop));
    assert_eq!(
        model(&m).notice,
        Some(Notice {
            text: "D is already used for Pan right.".into(),
            warn: true
        })
    );
    assert!(m.settings().keys.is_empty(), "nothing changed");
    // A free key then does it, and the refusal is gone.
    assert_eq!(
        m.handle(Event::Key(KeyCode::KeyV)),
        [Outcome::Changed(Change::Keys)]
    );
    assert!(!model(&m).notice.unwrap().warn);
}

#[test]
fn esc_while_a_key_is_awaited_ends_the_wait_and_nothing_else() {
    let mut m = keys_menu();
    click(&mut m, Item::Rebind(Action::OrderStop));
    assert!(m.handle(Event::Key(KeyCode::Escape)).is_empty());
    assert_eq!(m.capturing(), None);
    assert!(m.settings().keys.is_empty());
    assert_eq!(m.stack(), [Screen::Pause, Screen::Settings(Page::Keys)]);
    // The same through the menu key itself.
    click(&mut m, Item::Rebind(Action::OrderStop));
    assert!(m.handle(Event::Escape).is_empty());
    assert_eq!(m.capturing(), None);
    assert_eq!(m.stack(), [Screen::Pause, Screen::Settings(Page::Keys)]);
    assert_eq!(
        model(&m).notice.unwrap().text,
        "Click a key, then press the new one. Esc cancels."
    );
}

#[test]
fn reset_puts_one_key_or_all_keys_back() {
    let mut m = keys_menu();
    for (action, key) in [
        (Action::OrderStop, KeyCode::KeyV),
        (Action::OrderHold, KeyCode::KeyN),
    ] {
        click(&mut m, Item::Rebind(action));
        m.handle(Event::Key(key));
    }
    assert_eq!(m.settings().keys.len(), 2);
    assert_eq!(
        click(&mut m, Item::ResetKey(Action::OrderStop)),
        [Outcome::Changed(Change::Keys)]
    );
    assert_eq!(m.settings().keys.len(), 1);
    assert_eq!(
        click(&mut m, Item::ResetAllKeys),
        [Outcome::Changed(Change::Keys)]
    );
    assert!(m.settings().keys.is_empty());
    let shown = model(&m);
    assert_eq!(row(&shown, "Stop")[0].text, "C");
}

/// The list names every action of input.ron that a key can be given to, except the menu key: a
/// binding the player cannot reach would be a hidden one.
#[test]
fn no_action_with_a_key_is_missing_from_the_list() {
    let look = MenuLook::embedded();
    let listed: Vec<Action> = look
        .key_groups
        .iter()
        .flat_map(|g| g.rows.iter().map(|r| r.action))
        .collect();
    let shipped = Bindings::builtin();
    for action in Action::ALL {
        let has_key = shipped
            .for_action(action)
            .iter()
            .any(|b| matches!(b.trigger, Trigger::Key(_)));
        let wanted = has_key && crate::settings::is_rebindable(action);
        assert_eq!(listed.contains(&action), wanted, "{action:?}");
    }
    assert_eq!(listed.len(), 43);
}

#[test]
fn open_preset_opens_what_the_screenshots_ask_for() {
    let mut m = menu();
    assert_eq!(m.open_preset(Preset::Keys), [Outcome::Paused]);
    assert_eq!(m.stack(), [Screen::Pause, Screen::Settings(Page::Keys)]);
    let mut m = menu();
    m.open_preset(Preset::Accessibility);
    assert_eq!(m.screen(), Some(Screen::Settings(Page::Accessibility)));
    let mut m = menu();
    assert!(m.open_preset(Preset::Start).is_empty());
    assert_eq!(m.stack(), [Screen::Start]);
    for (name, preset) in [
        ("start", Preset::Start),
        ("pause", Preset::Pause),
        ("keys", Preset::Keys),
        ("graphics", Preset::Graphics),
        ("accessibility", Preset::Accessibility),
        ("sound", Preset::Sound),
        ("skirmish", Preset::Skirmish),
        ("campaign", Preset::Campaign),
    ] {
        assert_eq!(Preset::parse(name), Some(preset));
    }
    assert_eq!(Preset::parse("lobby"), None);
}

/// The menu's `set_shipped` (the hot reload of `input.ron`) checks the player's overrides against the
/// new file and says what it dropped.
#[test]
fn a_reloaded_input_ron_drops_the_overrides_it_now_clashes_with() {
    let mut settings = Settings::default();
    settings
        .rebind(&Bindings::builtin(), Action::CameraPanLeft, KeyCode::KeyJ)
        .unwrap();
    let mut m = Menu::new(settings, Bindings::builtin());
    assert!(m.set_shipped(Bindings::builtin()).is_empty());
    assert!(m.settings().keys.contains_key(&Action::CameraPanLeft));
    let mut edited = Bindings::builtin();
    edited.bindings.insert(
        Action::OrderStop,
        vec![sf_engine::input::Binding::new(Trigger::Key(KeyCode::KeyJ))],
    );
    let said = m.set_shipped(edited.clone());
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(m.settings().keys.is_empty());
    assert_eq!(
        m.shipped().for_action(Action::OrderStop),
        edited.for_action(Action::OrderStop)
    );
}

/// WP9.4c: the level of the computer opponent. The start menu shows it (Normal until the player chooses),
/// a click on its button goes to the next one and wraps round, the change is a setting to save, and the
/// outcome that starts the match against the computer carries the level that was showing.
#[test]
fn the_ai_level_is_chosen_in_the_start_menu_and_carried_by_the_outcome_that_starts_the_match() {
    let mut m = menu();
    m.open_start();
    let shown = |m: &Menu| {
        let model = model(m);
        let c = model
            .buttons
            .iter()
            .find(|c| c.item == Item::CycleAiLevel)
            .expect("the level button");
        c.text.clone()
    };
    assert_eq!(shown(&m), "Computer level: Normal");
    assert_eq!(m.settings().ai_level, None);
    for (word, saved) in [
        ("Hard", "hard"),
        ("Unfair", "unfair"),
        ("Easy", "easy"),
        ("Normal", "normal"),
        ("Hard", "hard"),
    ] {
        assert_eq!(
            click(&mut m, Item::CycleAiLevel),
            [Outcome::Changed(Change::AiLevel)]
        );
        assert_eq!(shown(&m), format!("Computer level: {word}"));
        assert_eq!(m.settings().ai_level.as_deref(), Some(saved));
        assert_eq!(m.screen(), Some(Screen::Start), "the menu stays open");
    }
    // "Match against the computer" opens the setup screen; its Start carries the level that was showing.
    assert_eq!(click(&mut m, Item::StartAiMatch), [Outcome::ListMaps]);
    m.set_map_rows(vec![fake_row("m1", "One", (96, 96), 2)]);
    assert_eq!(
        click(&mut m, Item::StartSkirmish),
        [Outcome::StartSkirmish {
            map: 0,
            level: "hard"
        }]
    );
    // The plain match carries no level.
    m.open_start();
    assert_eq!(click(&mut m, Item::StartMatch), [Outcome::StartMatch]);
    // A saved level that is not shipped (a settings file of another version) shows and plays as Normal.
    let mut odd = Menu::new(
        Settings {
            ai_level: Some("brutal".into()),
            ..Settings::default()
        },
        Bindings::builtin(),
    );
    odd.open_start();
    assert_eq!(shown(&odd), "Computer level: Normal");
    click(&mut odd, Item::StartAiMatch);
    odd.set_map_rows(vec![fake_row("m1", "One", (96, 96), 2)]);
    assert_eq!(
        click(&mut odd, Item::StartSkirmish),
        [Outcome::StartSkirmish {
            map: 0,
            level: "normal"
        }]
    );
}

// --- WP13.3a: quick save and load in the pause menu -----------------------------------------------------------

#[test]
fn the_pause_menus_save_entry_is_an_outcome_and_load_game_opens_the_list() {
    let mut m = menu();
    m.open_pause();
    // Quick save is always there; the menu stays open and the game does the saving.
    assert!(model(&m).buttons[1].enabled);
    assert_eq!(click(&mut m, Item::QuickSave), [Outcome::QuickSave]);
    assert_eq!(m.screen(), Some(Screen::Pause));
    // Load game is always live: the list says when there is nothing in it.
    assert!(model(&m).buttons[2].enabled);
    assert_eq!(click(&mut m, Item::OpenSaves), [Outcome::ListSaves]);
    assert_eq!(m.stack(), [Screen::Pause, Screen::Saves]);
    // The game closes the menu after a good load.
    m.close_over_load();
    assert!(!m.is_open());
}

#[test]
fn what_a_save_said_shows_under_the_pause_buttons_until_the_menu_changes() {
    let mut m = menu();
    // Nothing is said while no menu is open.
    m.say("ignored", true);
    m.open_pause();
    assert_eq!(model(&m).notice, None);
    m.say("Game saved", false);
    let n = model(&m).notice.expect("a line under the buttons");
    assert_eq!((n.text.as_str(), n.warn), ("Game saved", false));
    m.say("Save failed: x", true);
    assert!(model(&m).notice.unwrap().warn);
    // Opening the settings and coming back drops it.
    click(&mut m, Item::OpenSettings);
    click(&mut m, Item::Back);
    assert_eq!(model(&m).notice, None);
}

// --- WP13.3b-1: the load list --------------------------------------------------------------------------------

use crate::menu_look::FileKind;
use crate::quick_save::{RowInfo, RowStatus, SaveRow};
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

/// A row of the list for `file` under its shipped name, written at a fixed time.
fn save_row(file: &str, status: RowStatus, tick: u64) -> SaveRow {
    let (kind, label) = MenuLook::embedded().save_name(file);
    SaveRow {
        path: PathBuf::from(file),
        file: file.to_owned(),
        kind,
        label,
        modified: Some(UNIX_EPOCH + Duration::from_secs(1_800_000_000)),
        info: (status == RowStatus::Ok || status == RowStatus::MatchMissing).then(|| RowInfo {
            name: "matches/m1_ai.ron".to_owned(),
            ai_level: Some("hard".to_owned()),
            tick,
        }),
        status,
    }
}

/// The start menu with a list of rows open.
fn list_of(rows: Vec<SaveRow>) -> Menu {
    let mut m = menu();
    m.open_start();
    assert_eq!(click(&mut m, Item::OpenSaves), [Outcome::ListSaves]);
    m.set_save_rows(rows);
    m
}

#[test]
fn load_game_opens_the_list_and_back_and_esc_return_to_the_screen_it_came_from() {
    for start in [true, false] {
        let mut m = menu();
        let under = if start {
            m.open_start();
            Screen::Start
        } else {
            m.open_pause();
            Screen::Pause
        };
        assert_eq!(click(&mut m, Item::OpenSaves), [Outcome::ListSaves]);
        assert_eq!(m.stack(), [under, Screen::Saves]);
        let shown = model(&m);
        assert_eq!(
            (shown.kind, shown.title.as_str()),
            (Kind::List, "Load game")
        );
        assert_eq!(texts(&shown.footer), ["Back"]);
        // Back and Esc each go back one screen.
        assert!(click(&mut m, Item::Back).is_empty());
        assert_eq!(m.stack(), [under]);
        click(&mut m, Item::OpenSaves);
        assert!(m.handle(Event::Escape).is_empty());
        assert_eq!(
            m.stack(),
            [under],
            "Esc on the list goes back, not out of the menu"
        );
    }
}

#[test]
fn an_empty_list_says_so() {
    let m = list_of(Vec::new());
    assert_eq!(model(&m).rows, [Row::Note("No saved games yet".to_owned())]);
}

/// A row says what the file is, its match with level and game time, when it was written, and offers Load and
/// Delete; the texts are the shipped words.
#[test]
fn a_row_shows_kind_match_level_game_time_and_date_and_offers_load_and_delete() {
    let m = list_of(vec![save_row("auto2.sfsg", RowStatus::Ok, 2_500)]);
    let shown = model(&m);
    let controls = row(&shown, "Autosave 2");
    assert_eq!(
        texts(controls),
        [
            "m1_ai, Hard, 02:05",
            "2027-01-15 08:00 UTC",
            "Load",
            "Watch from start",
            "Delete"
        ]
    );
    assert_eq!(
        items(controls),
        [
            Item::Noop,
            Item::Noop,
            Item::LoadRow(0),
            Item::WatchRow(0),
            Item::DeleteRow(0)
        ]
    );
    // The two texts are labels; the buttons are live.
    assert_eq!(
        controls.iter().map(|c| c.enabled).collect::<Vec<_>>(),
        [false, false, true, true, true]
    );
    assert_eq!(
        controls.iter().map(|c| c.weight).collect::<Vec<_>>(),
        [5, 5, 4, 5, 2]
    );
    // A file with a name of its own shows under it; a match with no computer says so.
    let mut other = save_row("mine.sfsg", RowStatus::Ok, 20);
    other.info.as_mut().unwrap().ai_level = None;
    assert_eq!(other.kind, FileKind::Other);
    let m = list_of(vec![other]);
    let shown = model(&m);
    assert_eq!(
        texts(row(&shown, "mine.sfsg"))[0],
        "m1_ai, no computer, 00:01"
    );
}

/// A row that cannot be loaded shows its status in place of Load, has no way to ask for a load, and can be
/// deleted.
#[test]
fn a_status_row_has_no_load_button_and_a_click_on_load_does_nothing() {
    for (status, word) in [
        (RowStatus::Older, "older version"),
        (RowStatus::Newer, "newer version"),
        (RowStatus::Damaged, "damaged"),
        (RowStatus::MatchMissing, "match file not found"),
    ] {
        let mut m = list_of(vec![save_row("quick.sfsg", status, 100)]);
        let shown = model(&m);
        let controls = row(&shown, "Quick save");
        assert_eq!(texts(controls)[2..], [word, "", "Delete"], "{status:?}");
        assert_eq!(controls[2].item, Item::Noop, "{status:?}");
        assert!(
            !items(controls).contains(&Item::LoadRow(0)),
            "{status:?}: no Load"
        );
        assert!(controls[3].blank, "the place of Watch is kept empty");
        assert_eq!(controls[4].item, Item::DeleteRow(0));
        // Even a click that is made anyway does not load.
        assert!(click(&mut m, Item::LoadRow(0)).is_empty(), "{status:?}");
    }
    // A row with no header shows a dash for the match.
    let m = list_of(vec![save_row("quick.sfsg", RowStatus::Damaged, 0)]);
    assert_eq!(texts(row(&model(&m), "Quick save"))[0], "-");
    // A good row's Load is an outcome carrying the row.
    let mut m = list_of(vec![
        save_row("quick.sfsg", RowStatus::Ok, 100),
        save_row("auto1.sfsg", RowStatus::Ok, 200),
    ]);
    assert_eq!(click(&mut m, Item::LoadRow(1)), [Outcome::LoadSave(1)]);
    assert!(click(&mut m, Item::LoadRow(2)).is_empty(), "no such row");
}

/// Delete asks first: the first click turns the row's Load into "Delete?" and Delete into "Yes"; only the second
/// click on the same row is an outcome; any other click, another row's Delete or leaving the list takes the
/// question back.
#[test]
fn delete_asks_before_it_deletes() {
    let mut m = list_of(vec![
        save_row("quick.sfsg", RowStatus::Ok, 100),
        save_row("auto1.sfsg", RowStatus::Damaged, 0),
    ]);
    assert!(
        click(&mut m, Item::DeleteRow(0)).is_empty(),
        "the first click only asks"
    );
    assert_eq!(m.delete_asked(), Some(0));
    let asking_model = model(&m);
    let asking = row(&asking_model, "Quick save");
    assert_eq!(texts(asking)[2..], ["Delete?", "", "Yes"]);
    assert_eq!(asking[4].item, Item::DeleteRow(0));
    assert!(asking[4].selected, "Yes has the ring");
    // The other row is as it was.
    assert_eq!(
        texts(row(&asking_model, "Autosave 1"))[2..],
        ["damaged", "", "Delete"]
    );
    // The second click on the same row deletes, once.
    assert_eq!(click(&mut m, Item::DeleteRow(0)), [Outcome::DeleteSave(0)]);
    assert_eq!(m.delete_asked(), None);
    assert!(click(&mut m, Item::DeleteRow(0)).is_empty(), "asks again");
    // Another row's Delete moves the question there; it does not delete either row.
    assert!(click(&mut m, Item::DeleteRow(1)).is_empty());
    assert_eq!(m.delete_asked(), Some(1));
    assert_eq!(
        texts(row(&model(&m), "Autosave 1"))[2..],
        ["Delete?", "", "Yes"]
    );
    // Any other click takes the question back: the next Delete asks again.
    click(&mut m, Item::Noop);
    assert_eq!(m.delete_asked(), None);
    assert!(click(&mut m, Item::DeleteRow(1)).is_empty());
    click(&mut m, Item::Back);
    assert_eq!(m.delete_asked(), None);
    // Fresh rows (after a delete) also start with no question.
    click(&mut m, Item::OpenSaves);
    m.set_save_rows(vec![save_row("quick.sfsg", RowStatus::Ok, 1)]);
    click(&mut m, Item::DeleteRow(0));
    m.set_save_rows(vec![save_row("quick.sfsg", RowStatus::Ok, 1)]);
    assert_eq!(m.delete_asked(), None);
    assert!(click(&mut m, Item::DeleteRow(5)).is_empty(), "no such row");
}

/// More rows than the window holds: the ones that fit, and a line that says how many are left out.
#[test]
fn a_long_list_says_how_many_rows_it_leaves_out() {
    let rows: Vec<SaveRow> = (0..6)
        .map(|i| save_row(&format!("s{i}.sfsg"), RowStatus::Ok, 100 + i))
        .collect();
    let m = list_of(rows);
    let shown = m
        .model(Fit {
            rows: 4,
            columns: 1,
        })
        .unwrap();
    assert_eq!(shown.rows.len(), 4);
    assert_eq!(
        shown.rows[3],
        Row::Note("3 more saved games are not shown".to_owned())
    );
    // They all fit: no line.
    let shown = m
        .model(Fit {
            rows: 6,
            columns: 1,
        })
        .unwrap();
    assert_eq!(shown.rows.len(), 6);
    assert!(shown.rows.iter().all(|r| matches!(r, Row::Setting { .. })));
}

/// What a load or a delete said shows under the list.
#[test]
fn what_a_load_or_a_delete_said_shows_under_the_list() {
    let mut m = list_of(vec![save_row("quick.sfsg", RowStatus::Ok, 1)]);
    m.say("Load failed: x", true);
    let n = model(&m).notice.expect("a line under the list");
    assert_eq!((n.text.as_str(), n.warn), ("Load failed: x", true));
}

#[test]
fn the_saves_preset_opens_the_list_over_the_pause_menu() {
    assert_eq!(Preset::parse("saves"), Some(Preset::Saves));
    let mut m = menu();
    assert_eq!(
        m.open_preset(Preset::Saves),
        [Outcome::Paused, Outcome::ListSaves]
    );
    assert_eq!(m.stack(), [Screen::Pause, Screen::Saves]);
}

// --- WP13.2c: Watch from start and Watch last game ---------------------------------------------------------------

/// The last match's row says "replay only" where Load would be, has Watch from start and Delete, and a Load click
/// does nothing; Watch is an outcome carrying the row, not for a row that cannot be read, and asking for Delete
/// takes the Watch button away like Load.
#[test]
fn the_last_match_row_is_replay_only_and_watch_is_an_outcome() {
    let mut m = list_of(vec![
        save_row("last_match.sfsg", RowStatus::Ok, 3_000),
        save_row("quick.sfsg", RowStatus::Ok, 100),
        save_row("auto1.sfsg", RowStatus::Damaged, 0),
    ]);
    let shown = model(&m);
    let last = row(&shown, "Last match");
    assert_eq!(
        texts(last)[2..],
        ["replay only", "Watch from start", "Delete"]
    );
    assert_eq!(
        items(last)[2..],
        [Item::Noop, Item::WatchRow(0), Item::DeleteRow(0)]
    );
    assert!(!last[2].enabled, "the mark is a label");
    assert!(click(&mut m, Item::LoadRow(0)).is_empty(), "no Load for it");
    assert_eq!(click(&mut m, Item::WatchRow(0)), [Outcome::WatchSave(0)]);
    assert_eq!(click(&mut m, Item::WatchRow(1)), [Outcome::WatchSave(1)]);
    assert!(click(&mut m, Item::WatchRow(2)).is_empty(), "a damaged row");
    assert!(click(&mut m, Item::WatchRow(3)).is_empty(), "no such row");
    assert!(m.screen() == Some(Screen::Saves), "the list stays open");
    // Asking for Delete: Delete? and Yes, no Watch.
    assert!(click(&mut m, Item::DeleteRow(1)).is_empty());
    let asking = model(&m);
    assert_eq!(
        texts(row(&asking, "Quick save"))[2..],
        ["Delete?", "", "Yes"]
    );
}

/// "Watch last game" is an outcome only on the start menu and only with the file; the menu stays open for the game
/// to close it when the replay runs.
#[test]
fn watch_last_game_is_an_outcome_only_with_the_file_on_the_start_menu() {
    let mut m = menu();
    m.open_start();
    let entry = |m: &Menu| {
        model(m)
            .buttons
            .into_iter()
            .find(|c| c.item == Item::WatchLast)
            .unwrap()
    };
    assert!(!entry(&m).enabled);
    assert!(click(&mut m, Item::WatchLast).is_empty());
    m.set_last_match(true);
    assert!(entry(&m).enabled);
    assert_eq!(click(&mut m, Item::WatchLast), [Outcome::WatchLast]);
    assert_eq!(m.screen(), Some(Screen::Start), "the menu stays");
    // Not from the pause menu, which has no such entry.
    let mut p = menu();
    p.set_last_match(true);
    p.open_pause();
    assert!(
        !model(&p).buttons.iter().any(|c| c.item == Item::WatchLast),
        "no entry"
    );
    assert!(click(&mut p, Item::WatchLast).is_empty());
}

/// Every row of the list has five places with the same weights, so that the columns line up whether the row can be
/// loaded, only watched, or neither.
#[test]
fn every_row_of_the_list_has_the_same_five_columns() {
    let m = list_of(vec![
        save_row("quick.sfsg", RowStatus::Ok, 100),
        save_row("last_match.sfsg", RowStatus::Ok, 100),
        save_row("auto1.sfsg", RowStatus::Older, 0),
        save_row("auto2.sfsg", RowStatus::MatchMissing, 0),
        save_row("auto3.sfsg", RowStatus::Damaged, 0),
    ]);
    let shown = model(&m);
    let l = &MenuLook::embedded().saves.list;
    for row in &shown.rows {
        let Row::Setting { label, controls } = row else {
            panic!("a row")
        };
        let weights: Vec<u8> = controls.iter().map(|c| c.weight).collect();
        assert_eq!(
            weights,
            [
                l.info_weight,
                l.when_weight,
                l.action_weight,
                l.watch_weight,
                l.delete_weight
            ],
            "{label}"
        );
    }
}

// --- WP15.1b-2: the setup screen of the match against the computer --------------------------------------------

/// The start menu with the setup screen open over it and `rows` handed over, as the runner does.
fn setup(rows: Vec<MapRow>) -> Menu {
    let mut m = menu();
    m.open_start();
    assert_eq!(click(&mut m, Item::StartAiMatch), [Outcome::ListMaps]);
    m.set_map_rows(rows);
    m
}

fn two_maps() -> Vec<MapRow> {
    vec![
        fake_row("m1", "Lakeside Ridges", (96, 96), 2),
        fake_row("m2", "Two Bridges", (112, 112), 2),
    ]
}

fn picks(model: &Model) -> Vec<usize> {
    model
        .rows
        .iter()
        .filter_map(|r| match r {
            Row::Setting { controls, .. } => Some(controls),
            _ => None,
        })
        .flatten()
        .filter_map(|c| match c.item {
            Item::PickMap(i) => Some(i),
            _ => None,
        })
        .collect()
}

#[test]
fn the_setup_screen_shows_the_level_the_maps_with_size_and_players_and_start_and_back() {
    let m = setup(two_maps());
    assert_eq!(m.screen(), Some(Screen::Skirmish));
    assert_eq!(m.stack(), [Screen::Start, Screen::Skirmish]);
    let model = model(&m);
    assert_eq!(model.kind, Kind::List);
    assert_eq!(model.title, "Match against the computer");
    // The level, then a row for each map.
    assert_eq!(model.rows.len(), 3);
    assert_eq!(texts(row(&model, "Computer level")), ["Normal"]);
    assert_eq!(items(row(&model, "Computer level")), [Item::CycleAiLevel]);
    let one = row(&model, "Lakeside Ridges");
    assert_eq!(texts(one), ["96 x 96, 2 players", "Chosen"]);
    assert_eq!(items(one), [Item::Noop, Item::PickMap(0)]);
    assert_eq!(
        texts(row(&model, "Two Bridges")),
        ["112 x 112, 2 players", "Choose"]
    );
    assert_eq!(texts(&model.footer), ["Start", "Back"]);
    assert_eq!(items(&model.footer), [Item::StartSkirmish, Item::Back]);
    assert!(model.footer.iter().all(|c| c.enabled));
    assert_eq!(model.notice, None);
}

/// No choice made: the first map that can be played is the chosen one; choosing another moves the ring, is a setting
/// to save, and Start carries that row.
#[test]
fn the_first_playable_map_is_chosen_until_the_player_chooses() {
    let mut m = setup(vec![
        broken_row("a", "Broken", "no map"),
        fake_row("m1", "One", (96, 96), 2),
        fake_row("m2", "Two", (112, 112), 2),
    ]);
    assert_eq!(m.chosen_map(), Some(1));
    let ring = |m: &Menu| -> Vec<bool> {
        let md = model(m);
        ["One", "Two"]
            .iter()
            .map(|l| row(&md, l)[1].selected)
            .collect()
    };
    assert_eq!(ring(&m), [true, false]);
    assert_eq!(m.settings().skirmish_map, None);
    assert_eq!(
        click(&mut m, Item::PickMap(2)),
        [Outcome::Changed(Change::SkirmishMap)]
    );
    assert_eq!(m.settings().skirmish_map.as_deref(), Some("m2"));
    assert_eq!(ring(&m), [false, true]);
    assert_eq!(
        click(&mut m, Item::StartSkirmish),
        [Outcome::StartSkirmish {
            map: 2,
            level: "normal"
        }]
    );
    assert!(!m.is_open());
}

/// A remembered map that is gone from the list, or cannot be played, is read as the first playable one.
#[test]
fn a_remembered_map_that_is_gone_or_broken_falls_back() {
    for remembered in ["gone", "a"] {
        let mut m = Menu::new(
            Settings {
                skirmish_map: Some(remembered.into()),
                ..Settings::default()
            },
            Bindings::builtin(),
        );
        m.open_start();
        click(&mut m, Item::StartAiMatch);
        m.set_map_rows(vec![
            broken_row("a", "Broken", "no map"),
            fake_row("m1", "One", (96, 96), 2),
        ]);
        assert_eq!(m.chosen_map(), Some(1), "{remembered}");
    }
    // A remembered map that is listed and fine wins over an earlier one.
    let mut m = Menu::new(
        Settings {
            skirmish_map: Some("m2".into()),
            ..Settings::default()
        },
        Bindings::builtin(),
    );
    m.open_start();
    click(&mut m, Item::StartAiMatch);
    m.set_map_rows(two_maps());
    assert_eq!(m.chosen_map(), Some(1));
}

/// A map that cannot be played shows its reason and has no button; clicking its index anyway does nothing; Start
/// is greyed out and says so when nothing can be played.
#[test]
fn a_map_that_cannot_be_played_has_no_button_and_start_is_off_when_none_can() {
    let mut m = setup(vec![broken_row(
        "a",
        "Broken one",
        "cannot read C:\\Users\\someone\\assets/matches/x.ron: os error 2",
    )]);
    let md = model(&m);
    let broken = row(&md, "Broken one");
    // The player reads a short line; the reason (with the path of the computer) is for the log.
    assert_eq!(texts(broken), ["This map cannot be played"]);
    for t in texts(broken) {
        assert!(
            !t.contains('/') && !t.contains('\\') && !t.contains(':'),
            "{t}"
        );
    }
    assert_eq!(items(broken), [Item::Noop]);
    assert!(picks(&md).is_empty());
    assert!(!md.footer[0].enabled);
    assert_eq!(
        md.notice.as_ref().map(|n| (n.text.as_str(), n.warn)),
        Some(("No map that can be played is listed", true))
    );
    assert!(click(&mut m, Item::PickMap(0)).is_empty());
    assert_eq!(m.settings().skirmish_map, None);
    assert!(click(&mut m, Item::StartSkirmish).is_empty());
    assert_eq!(m.screen(), Some(Screen::Skirmish), "nothing started");
}

/// An empty list says so, and Back still works.
#[test]
fn an_empty_list_says_so_and_cannot_start() {
    let mut m = setup(Vec::new());
    let md = model(&m);
    assert!(
        md.rows
            .iter()
            .any(|r| matches!(r, Row::Note(t) if t == "No maps are listed"))
    );
    assert!(!md.footer[0].enabled);
    assert!(click(&mut m, Item::StartSkirmish).is_empty());
    assert!(click(&mut m, Item::Back).is_empty());
    assert_eq!(m.stack(), [Screen::Start]);
}

/// Start works only on the setup screen: a click on it from any other menu is nothing.
#[test]
fn start_does_nothing_outside_the_setup_screen() {
    let mut m = setup(two_maps());
    click(&mut m, Item::Back);
    assert!(click(&mut m, Item::StartSkirmish).is_empty());
    assert!(m.is_open());
    let mut p = menu();
    p.open_pause();
    p.set_map_rows(two_maps());
    assert!(click(&mut p, Item::StartSkirmish).is_empty());
}

/// Back and Esc each leave the setup screen for the start menu, with nothing for the game to do; Esc on the start
/// menu stays; the settings opened from here come back to the start menu, not to the setup.
#[test]
fn back_and_escape_return_one_level() {
    let mut m = setup(two_maps());
    assert!(click(&mut m, Item::Back).is_empty());
    assert_eq!(m.stack(), [Screen::Start]);
    click(&mut m, Item::StartAiMatch);
    assert!(m.handle(Event::Escape).is_empty());
    assert_eq!(m.stack(), [Screen::Start]);
    assert!(m.handle(Event::Escape).is_empty());
    assert_eq!(m.stack(), [Screen::Start]);
    // The preset for the screenshots.
    let mut m = menu();
    assert_eq!(m.open_preset(Preset::Skirmish), [Outcome::ListMaps]);
    assert_eq!(m.stack(), [Screen::Start, Screen::Skirmish]);
}

/// The level button of the screen is the start menu's: the same setting, the same outcome.
#[test]
fn the_level_on_the_setup_screen_is_the_same_setting() {
    let mut m = setup(two_maps());
    assert_eq!(
        click(&mut m, Item::CycleAiLevel),
        [Outcome::Changed(Change::AiLevel)]
    );
    assert_eq!(m.settings().ai_level.as_deref(), Some("hard"));
    assert_eq!(texts(row(&model(&m), "Computer level")), ["Hard"]);
    assert_eq!(
        click(&mut m, Item::StartSkirmish),
        [Outcome::StartSkirmish {
            map: 0,
            level: "hard"
        }]
    );
}

/// Ten maps at any number of rows the window holds: every one is on some page, no page is longer than the room,
/// the page row turns pages and greys out at both ends, and the page of the chosen map is the first one shown.
#[test]
fn ten_maps_are_all_reachable_by_pages_at_any_height() {
    let maps: Vec<MapRow> = (0..10)
        .map(|i| fake_row(&format!("m{i}"), &format!("Map {i}"), (96, 96), 2))
        .collect();
    for rows in [3usize, 4, 5, 8, 11, 12, 30] {
        let fit = Fit { rows, columns: 2 };
        let mut m = setup(maps.clone());
        let mut seen = Vec::new();
        let mut pages = 0;
        loop {
            let md = m.model(fit).unwrap();
            assert!(
                md.rows.len() <= rows.max(3),
                "{rows}: {} rows",
                md.rows.len()
            );
            seen.extend(picks(&md));
            pages += 1;
            let next = md.rows.iter().find_map(|r| match r {
                Row::Setting { controls, .. } => controls
                    .iter()
                    .find(|c| matches!(c.item, Item::MapsPage(_)) && c.text == "Next"),
                _ => None,
            });
            match next {
                Some(c) if c.enabled => {
                    click(&mut m, c.item);
                }
                _ => break,
            }
            assert!(pages <= 10, "{rows}: pages never end");
        }
        assert_eq!(seen, (0..10).collect::<Vec<_>>(), "{rows} rows");
        if rows >= 11 {
            assert_eq!(pages, 1, "{rows} rows hold ten maps and the level");
        }
    }
    // The first page the screen shows has the chosen map on it.
    let mut m = Menu::new(
        Settings {
            skirmish_map: Some("m9".into()),
            ..Settings::default()
        },
        Bindings::builtin(),
    );
    m.open_start();
    click(&mut m, Item::StartAiMatch);
    m.set_map_rows(maps);
    let md = m
        .model(Fit {
            rows: 5,
            columns: 2,
        })
        .unwrap();
    assert!(picks(&md).contains(&9));
    // The page row says where it is and greys out the ends.
    let page_row = md
        .rows
        .iter()
        .find_map(|r| match r {
            Row::Setting { label, controls } if label.starts_with("Page") => {
                Some((label.clone(), controls.clone()))
            }
            _ => None,
        })
        .unwrap();
    assert_eq!(page_row.0, "Page 4 of 4");
    assert_eq!(texts(&page_row.1), ["Previous", "Next"]);
    assert!(page_row.1[0].enabled && !page_row.1[1].enabled);
}

/// The picture of the chosen map is in the model only on a window with the rows and the columns for it, and it is
/// the chosen map's own.
#[test]
fn the_picture_shows_the_chosen_map_on_a_big_enough_window_only() {
    let mut m = setup(two_maps());
    let wide = Fit {
        rows: 12,
        columns: 2,
    };
    let first = m.model(wide).unwrap().preview.expect("a picture");
    click(&mut m, Item::PickMap(1));
    let second = m.model(wide).unwrap().preview.expect("a picture");
    assert_eq!(*first, *two_maps()[0].info().unwrap().preview);
    assert_eq!(*second, *two_maps()[1].info().unwrap().preview);
    for fit in [
        Fit {
            rows: 12,
            columns: 1,
        },
        Fit {
            rows: 8,
            columns: 2,
        },
        Fit {
            rows: 3,
            columns: 1,
        },
    ] {
        assert!(m.model(fit).unwrap().preview.is_none(), "{fit:?}");
    }
    // Nothing chosen (nothing playable): no picture.
    let none = setup(vec![broken_row("a", "B", "x")]);
    assert!(none.model(wide).unwrap().preview.is_none());
}

/// The chosen map is a lit plate that says "Chosen", its name is drawn gold; the others say "Choose"; the size line
/// is plain text (no plate, no hatching) and answers no click.
#[test]
fn the_chosen_map_is_lit_and_says_chosen_and_the_size_line_is_plain_text() {
    let mut m = setup(two_maps());
    let md = model(&m);
    let (one, two) = (row(&md, "Lakeside Ridges"), row(&md, "Two Bridges"));
    assert_eq!(texts(one), ["96 x 96, 2 players", "Chosen"]);
    assert_eq!(texts(two), ["112 x 112, 2 players", "Choose"]);
    let flags = |r: &[Control]| r.iter().map(|c| (c.lit, c.plain)).collect::<Vec<_>>();
    assert_eq!(flags(one), [(false, true), (true, false)]);
    assert_eq!(flags(two), [(false, true), (false, false)]);
    assert!(one.iter().all(|c| !c.plain || !c.enabled));
    click(&mut m, Item::PickMap(1));
    let md = model(&m);
    assert_eq!(texts(row(&md, "Two Bridges"))[1], "Chosen");
    assert_eq!(texts(row(&md, "Lakeside Ridges"))[1], "Choose");
    assert_eq!(md.preview_name.as_deref(), Some("Two Bridges"));
}

// --- WP12.8-6: the campaign and the result of a mission ----------------------------------------------------------

use crate::campaign_list::{MissionEnd, MissionRow, MissionState, fake_row as mission};
use crate::campaign_progress::Trouble;

/// The start menu with the campaign screen open over it and `states` handed over, as the runner does.
fn campaign(states: &[MissionState]) -> Menu {
    let mut m = menu();
    m.open_start();
    assert_eq!(click(&mut m, Item::OpenCampaign), [Outcome::ListCampaign]);
    m.set_campaign("The Test", missions(states), None);
    m
}

fn missions(states: &[MissionState]) -> Vec<MissionRow> {
    states
        .iter()
        .enumerate()
        .map(|(i, s)| mission(i + 1, *s))
        .collect()
}

fn mission_picks(model: &Model) -> Vec<usize> {
    model
        .rows
        .iter()
        .filter_map(|r| match r {
            Row::Setting { controls, .. } => Some(controls),
            _ => None,
        })
        .flatten()
        .filter_map(|c| match c.item {
            Item::PickMission(i) => Some(i),
            _ => None,
        })
        .collect()
}

fn start_of(m: &Menu) -> Control {
    let model = model(m);
    assert_eq!(model.footer[0].item, Item::StartMission);
    model.footer[0].clone()
}

#[test]
fn the_campaign_screen_shows_each_mission_with_place_and_state_and_what_the_chosen_one_is_about() {
    use MissionState::{Broken, Done, Locked, NotBuilt, Open};
    let mut m = campaign(&[Done, Open, Locked, NotBuilt, Broken]);
    let shown = model(&m);
    assert_eq!(
        (shown.kind, shown.title.as_str()),
        (Kind::List, "Campaign: The Test")
    );
    let place = "A place of at most forty characters here";
    for (label, state, button) in [
        ("1. Mission title 1", "Done", "Choose"),
        ("2. Mission title 2", "Open", "Chosen"),
        ("3. Mission title 3", "Locked", "Choose"),
        ("4. Mission title 4", "Not built yet", "Choose"),
        ("5. Mission title 5", "Cannot be played", "Choose"),
    ] {
        assert_eq!(texts(row(&shown, label)), [place, state, button]);
    }
    assert_eq!(mission_picks(&shown), [0, 1, 2, 3, 4]);
    // Under the rows: the chosen one, which is the open one, and what it is about.
    let about = |i: usize| m.mission_rows()[i].about.clone();
    assert_eq!(
        shown.rows[5..],
        [
            Row::Heading("2. Mission title 2".into()),
            Row::Note(about(1))
        ]
    );
    assert_eq!(
        texts(&shown.footer),
        ["Start", "Difficulty: Normal", "Back"]
    );
    assert_eq!(
        items(&shown.footer),
        [Item::StartMission, Item::CycleDifficulty, Item::Back]
    );
    // Start stands out from the others.
    assert!(shown.footer[0].lit && !shown.footer[1].lit && !shown.footer[2].lit);
    assert_eq!(shown.notice, None);
    let third = about(2);
    // Another one can be chosen to read about it: its line shows; Start is off on a mission that is not open.
    assert!(click(&mut m, Item::PickMission(2)).is_empty());
    assert_eq!(model(&m).rows.last(), Some(&Row::Note(third)));
    assert_eq!(model(&m).rows.len(), shown.rows.len());
}

/// Start is on for an open and a won mission only, and does nothing for the others, whatever is clicked.
#[test]
fn only_an_open_or_a_won_mission_starts() {
    use MissionState::{Broken, Done, Locked, NotBuilt, Open};
    for (state, starts) in [
        (Done, true),
        (Open, true),
        (Locked, false),
        (NotBuilt, false),
        (Broken, false),
    ] {
        let mut m = campaign(&[state, state]);
        click(&mut m, Item::PickMission(1));
        let start = start_of(&m);
        assert_eq!((start.enabled, start.lit), (starts, starts), "{state:?}");
        let out = click(&mut m, Item::StartMission);
        if starts {
            assert_eq!(out, [Outcome::StartMission { mission: 1 }]);
            assert!(!m.is_open());
        } else {
            assert!(out.is_empty(), "{state:?}");
            assert_eq!(m.screen(), Some(Screen::Campaign));
        }
    }
    // Only on its own screen.
    let mut m = campaign(&[Open]);
    click(&mut m, Item::Back);
    assert_eq!(m.stack(), [Screen::Start]);
    assert!(click(&mut m, Item::StartMission).is_empty());
    assert!(m.is_open());
}

#[test]
fn the_campaign_opens_on_the_first_open_mission_and_back_and_esc_return() {
    use MissionState::{Broken, Done, Locked, NotBuilt, Open};
    for (states, chosen) in [
        (&[Done, Open, Locked][..], Some(1)),
        (&[Open, Open][..], Some(0)),
        (&[Done, Done, NotBuilt][..], Some(1)),
        (&[Broken, Locked][..], Some(0)),
        (&[NotBuilt, NotBuilt][..], Some(0)),
        (&[][..], None),
    ] {
        let m = campaign(states);
        assert_eq!(m.chosen_mission(), chosen, "{states:?}");
        // A list with nothing to start says so.
        let nothing = !states.iter().any(|s| matches!(s, Open | Done));
        let notice = model(&m).notice.map(|n| n.text);
        assert_eq!(
            notice.as_deref(),
            nothing.then_some("No mission can be played yet")
        );
    }
    for event in [Event::Escape, Event::Click(Item::Back)] {
        let mut m = campaign(&[Open]);
        assert!(m.handle(event).is_empty());
        assert_eq!(m.stack(), [Screen::Start], "one level");
    }
}

/// The line on the campaign screen says what is wrong with the progress file, before anything else.
#[test]
fn the_campaign_screen_says_what_is_wrong_with_the_progress() {
    for (trouble, says) in [
        (Trouble::Broken, "is broken"),
        (Trouble::Newer, "newer game"),
        (Trouble::Unreadable, "cannot be read now"),
        (Trouble::Unsaved, "could not be saved"),
    ] {
        let mut m = campaign(&[]);
        m.set_campaign("T", missions(&[MissionState::NotBuilt]), Some(trouble));
        let notice = model(&m).notice.expect("a line");
        assert!(notice.warn && notice.text.contains(says), "{notice:?}");
    }
}

/// Ten missions at every height a window can give: each has a button on some page, the pages hold their height, and
/// the first page shown is the one of the chosen mission.
#[test]
fn ten_missions_are_all_reachable_by_pages_at_any_height() {
    let mut states = [MissionState::Locked; 10];
    states[..7].fill(MissionState::Done);
    states[7] = MissionState::Open;
    for rows in 3..=20 {
        let fit = Fit { rows, columns: 2 };
        let mut m = campaign(&states);
        let first = m.model(fit).unwrap();
        assert!(mission_picks(&first).contains(&7), "{rows} rows");
        assert!(first.rows.len() <= first.rows_per_column, "{rows} rows");
        assert!(first.rows_per_column <= rows, "{rows} rows");
        // The line about the chosen mission wraps: a second row is kept free for it, but in a very low window.
        let free = usize::from(rows >= 5);
        assert_eq!(
            first.rows_per_column,
            first.rows.len() + free,
            "{rows} rows"
        );
        let mut seen = Vec::new();
        for page in 0..10 {
            click(&mut m, Item::MissionsPage(page));
            let model = m.model(fit).unwrap();
            assert_eq!(model.rows_per_column, first.rows_per_column);
            assert_eq!(model.rows.len(), first.rows.len(), "{rows} rows");
            seen.extend(mission_picks(&model));
        }
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen, (0..10).collect::<Vec<_>>(), "{rows} rows");
    }
}

fn end(won: bool, next: Option<usize>) -> MissionEnd {
    MissionEnd {
        title: "The North Road".into(),
        won,
        closing: None,
        time: "12:34".into(),
        own_losses: 4,
        enemy_losses: 17,
        next,
        unsaved: false,
    }
}

fn ended(e: MissionEnd) -> Menu {
    let mut m = menu();
    assert_eq!(m.open_mission_result(e), [Outcome::Paused]);
    assert_eq!(m.stack(), [Screen::MissionResult]);
    m
}

#[test]
fn the_result_of_a_mission_says_how_it_went_and_offers_the_way_on() {
    let won = model(&ended(MissionEnd {
        closing: Some("MIRA: Junction clear.".into()),
        ..end(true, Some(3))
    }));
    assert_eq!(won.title, "Mission accomplished");
    assert_eq!(
        won.rows[..2],
        [
            Row::Heading("The North Road".into()),
            Row::Note("MIRA: Junction clear.".into())
        ]
    );
    assert_eq!(texts(row(&won, "Time")), ["12:34"]);
    assert_eq!(texts(row(&won, "Own losses")), ["4"]);
    assert_eq!(texts(row(&won, "Enemy losses")), ["17"]);
    assert_eq!(texts(&won.footer), ["Continue", "Try again", "Main menu"]);
    assert_eq!(
        items(&won.footer),
        [Item::NextMission, Item::Restart, Item::MainMenu]
    );
    assert_eq!(won.notice, None);
    let lost = model(&ended(end(false, Some(3))));
    assert_eq!(lost.title, "Mission failed");
    assert!(
        matches!(&lost.rows[1], Row::Note(t) if t.starts_with("The mission is lost")),
        "a sentence of its own without a closing message"
    );
    assert_eq!(texts(&lost.footer), ["Try again", "Missions", "Main menu"]);
    assert_eq!(
        items(&lost.footer),
        [Item::Restart, Item::OpenCampaign, Item::MainMenu]
    );
    for m in [&won, &lost] {
        let lit: Vec<bool> = m.footer.iter().map(|c| c.lit).collect();
        assert_eq!(lit, [true, false, false], "the way on stands out");
    }
    // A low window: the same facts on fewer lines.
    let low = ended(end(true, None))
        .model(Fit {
            rows: 3,
            columns: 1,
        })
        .unwrap();
    assert_eq!(
        low.rows,
        [
            Row::Note("The objectives of this mission are met.".into()),
            Row::Note("Time 12:34 · Own losses 4 · Enemy losses 17".into())
        ]
    );
    // A win that was not written is said.
    let unsaved = model(&ended(MissionEnd {
        unsaved: true,
        ..end(true, None)
    }));
    assert!(unsaved.notice.expect("a line").warn);
}

#[test]
fn the_buttons_of_the_result_go_where_they_say() {
    let mut m = ended(end(true, Some(3)));
    assert_eq!(
        click(&mut m, Item::NextMission),
        [Outcome::StartMission { mission: 3 }]
    );
    assert!(!m.is_open());
    // No next mission: the list, with the start menu under it and the game held.
    let mut m = ended(end(true, None));
    assert_eq!(
        click(&mut m, Item::NextMission),
        [Outcome::MainMenu, Outcome::ListCampaign]
    );
    assert_eq!(m.stack(), [Screen::Start, Screen::Campaign]);
    let mut m = ended(end(false, None));
    assert_eq!(
        click(&mut m, Item::OpenCampaign),
        [Outcome::MainMenu, Outcome::ListCampaign]
    );
    assert_eq!(m.stack(), [Screen::Start, Screen::Campaign]);
    let mut m = ended(end(false, None));
    assert_eq!(click(&mut m, Item::Restart), [Outcome::Restart]);
    assert!(!m.is_open());
    let mut m = ended(end(false, None));
    assert_eq!(click(&mut m, Item::MainMenu), [Outcome::MainMenu]);
    assert_eq!(m.stack(), [Screen::Start]);
    // Esc and Back do nothing: the mission is over.
    let mut m = ended(end(true, Some(3)));
    assert!(m.handle(Event::Escape).is_empty());
    assert!(click(&mut m, Item::Back).is_empty());
    assert_eq!(m.stack(), [Screen::MissionResult]);
    // It does not open over another menu.
    let mut m = menu();
    m.open_pause();
    assert!(m.open_mission_result(end(true, None)).is_empty());
    assert_eq!(m.stack(), [Screen::Pause]);
}
