//! The menus (WP11.5a): the start menu, the pause menu and the settings screen as a state machine that
//! knows nothing of windows, drawing or the simulation. Clicks, the Esc key and a pressed key go in
//! ([`Menu::handle`]); what the game has to do comes out ([`Outcome`]); what to draw is a plain
//! description ([`Menu::model`]) that `menu_view` lays out and the runner never looks into.
//!
//! The rules (what Esc does where, what a refused key says, which settings apply at once) are in
//! `docs/rules/menus.md`; every word and number is `assets/config/menu_look.ron`
//! ([`crate::menu_look`]).

use std::sync::Arc;

use sf_engine::winit::keyboard::KeyCode;
use sf_engine::{Action, Bindings};

use crate::ai_level::AiLevels;
use crate::backdrop::Backdrop;
use crate::campaign_list::{MissionEnd, MissionRow, MissionState};
use crate::campaign_progress::Trouble;
use crate::map_list::{MapPreview, MapRow};
use crate::menu_look::{FileKind, MenuLook, fill};
use crate::palette::Palette;
use crate::quick_save::{RowAction, RowStatus, SaveRow, game_time, row_actions, utc_date_time};
use crate::settings::{
    PaletteChoice, RebindError, Settings, SoundBase, SoundNow, Volume, WindowMode, binding_name,
    key_name, percent_of, primary_key_name, step_down, step_up,
};

/// The rows of the volumes on the sound page: the heading and the four sliders (the left column).
const SOUND_VOLUME_ROWS: usize = 5;

/// A page of the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Keys,
    Graphics,
    Accessibility,
    Sound,
}

impl Page {
    /// The tabs, left to right.
    pub const ALL: [Page; 4] = [Page::Keys, Page::Graphics, Page::Accessibility, Page::Sound];
}

/// A screen of the menu. The menus pile up: the settings lie on the start or the pause menu, and
/// going back uncovers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Start,
    Pause,
    Settings(Page),
    /// The list of saved games (WP13.3b-1), opened from the start or the pause menu.
    Saves,
    /// The setup of the match against the computer (WP15.1b-2): the maps, the level, Start and Back; opened from the
    /// start menu.
    Skirmish,
    /// The missions of the campaign (WP12.8-6): Start and Back; opened from the start menu.
    Campaign,
    /// How a mission of the campaign ended (WP12.8-6), over the held game. Nothing lies under it: it is left by one
    /// of its buttons.
    MissionResult,
    /// A game was started and the ground cannot be drawn yet (WP11.11v): the game waits; Back and Esc give it up.
    Loading,
}

/// What a click can mean: the identity of every button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// A label that does nothing (a page counter, the fixed menu key).
    Noop,
    StartMatch,
    /// "Match against the computer": opens the setup screen with the map list (WP15.1b-2; before it started the
    /// match `m1_ai` at once, WP9.4c).
    StartAiMatch,
    /// "Start" of the setup screen: the chosen map at the level the screen shows.
    StartSkirmish,
    /// Choose the map of this row (an index into [`Menu::map_rows`]) on the setup screen.
    PickMap(usize),
    /// Show this page of the map list.
    MapsPage(usize),
    /// "Campaign": opens the list of missions (WP12.8-6), from the start menu or from the result of a mission.
    OpenCampaign,
    /// Choose the mission of this row (an index into [`Menu::mission_rows`]).
    PickMission(usize),
    /// Show this page of the missions.
    MissionsPage(usize),
    /// The next difficulty of the campaign missions, wrapping round (WP12.8-9).
    CycleDifficulty,
    /// "Start" of the campaign screen: the chosen mission.
    StartMission,
    /// "Continue" of the result screen: the next mission, or the list when there is none to play.
    NextMission,
    /// The next level of the computer opponent, wrapping round (WP9.4c).
    CycleAiLevel,
    StartSandbox,
    Resume,
    /// Quick save, the same as its key (WP13.3a).
    QuickSave,
    /// "Load game": opens the list of saved games (WP13.3b-1).
    OpenSaves,
    /// Load the file of this row of the list.
    LoadRow(usize),
    /// Play the file of this row from the start of its match as a replay (WP13.2c).
    WatchRow(usize),
    /// "Watch last game": play the last finished match's file (WP13.2c); greyed out without the file.
    WatchLast,
    /// Delete the file of this row; the first click asks, the second one deletes.
    DeleteRow(usize),
    Restart,
    MainMenu,
    Quit,
    OpenSettings,
    Back,
    Page(Page),
    /// Show this page of the key list.
    KeysPage(usize),
    /// Wait for the new key of this action.
    Rebind(Action),
    ResetKey(Action),
    ResetAllKeys,
    SetWindow(WindowMode),
    SetFrameCap(Option<u32>),
    SetVsync(bool),
    /// The choice with this index in `ui_scales`.
    SetUiScale(usize),
    SetPalette(PaletteChoice),
    /// "HUD position": at the edges of a wide window (`true`) or in the centred 16:9 frame.
    SetHudEdges(bool),
    SetReduceMotion(bool),
    /// Choose this volume, in percent.
    SetVolume(Volume, u8),
    /// Play the test sound at this volume.
    TestVolume(Volume),
    /// "Use original Red Alert audio" on or off.
    SetRaAudio(bool),
}

/// What reaches the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Click(Item),
    /// Esc, the menu key.
    Escape,
    /// A key went down (only looked at while a key is awaited).
    Key(KeyCode),
}

/// Which setting changed: the game applies it and the settings are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Window,
    FrameCap,
    Vsync,
    UiScale,
    Palette,
    /// The HUD's place on a window wider than 16:9 (WP11.17i part two).
    HudEdges,
    ReduceMotion,
    Keys,
    /// A volume: the audio takes the new mix and the test sound of that slider plays.
    Volume(Volume),
    /// The original Red Alert audio switch.
    RaAudio,
    /// The level of the computer opponent (WP9.4c): only saved, nothing is applied until a match starts.
    AiLevel,
    /// The map chosen on the setup screen (WP15.1b-2): only saved, like the level.
    SkirmishMap,
}

/// What the game has to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The menu opened over a running game: hold the simulation.
    Paused,
    /// The menu closed over the game it was holding: let the simulation go on.
    Resumed,
    /// The pause menu's "Quick save" (WP13.3a): the game does what the quick-save key does.
    QuickSave,
    /// The list of saved games opened (WP13.3b-1): the game reads the folder and hands the rows over
    /// ([`Menu::set_save_rows`]).
    ListSaves,
    /// Load the file of this row of the list ([`Menu::save_row`]).
    LoadSave(usize),
    /// Delete the file of this row (the player has confirmed); the game then reads the folder again.
    DeleteSave(usize),
    /// Watch the file of this row from the start (WP13.2c). The menu stays open: the game closes it when the
    /// replay runs, and says why when it was refused.
    WatchSave(usize),
    /// Watch the last finished match (WP13.2c); same as `WatchSave`: the menu stays until the replay runs.
    WatchLast,
    /// Build the world again from the same setup and play it from the start.
    Restart,
    /// Play the M1 match from the start.
    StartMatch,
    /// Play the match against the computer opponent from the start, at this level, a profile name of
    /// `ai_levels.ron` (WP9.4c).
    StartAiMatch {
        level: &'static str,
    },
    /// The setup screen opened (WP15.1b-2): the game reads the listing folder and hands the rows over
    /// ([`Menu::set_map_rows`]).
    ListMaps,
    /// Play the map of this row ([`Menu::map_row`]) against the computer at this level from the start: the same
    /// match as `--match <the row's match file> --ai <level>` (WP15.1b-2).
    StartSkirmish {
        map: usize,
        level: &'static str,
    },
    /// The campaign screen opened (WP12.8-6): the game hands the missions over ([`Menu::set_campaign`]).
    ListCampaign,
    /// Play the mission with this index in the campaign from its start (WP12.8-6).
    StartMission {
        mission: usize,
    },
    /// Play the sandbox from the start.
    StartSandbox,
    /// The start menu is open over the game; hold the simulation.
    MainMenu,
    Quit,
    Changed(Change),
    /// The test button of a slider: play the test sound at that volume (no setting changed).
    PlayTest(Volume),
}

/// What the screen shows of the world outside the menu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Live {
    /// The window is in fullscreen now (F11 changes it without the settings).
    pub fullscreen: bool,
    /// How far the reading of the Red Alert files is (the sound page says so).
    pub ra: RaLoad,
}

/// What the audio knows of the player's Red Alert files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RaLoad {
    /// Not reading and nothing read.
    #[default]
    Off,
    /// The folder is being read.
    Loading,
    /// Read: `found` sounds in the folder, `mapped` game events that now use one of them.
    Ready { mapped: usize, found: usize },
}

/// How much of the key list fits the window: rows in a column and columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fit {
    pub rows: usize,
    pub columns: usize,
}

/// A menu to open at the start, for the screenshots (`--menu NAME`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Start,
    Pause,
    Keys,
    Graphics,
    Accessibility,
    Sound,
    /// The list of saved games over the pause menu (WP13.3b-1).
    Saves,
    /// The setup screen of the match against the computer, over the start menu (WP15.1b-2).
    Skirmish,
    /// The missions of the campaign, over the start menu (WP12.8-6).
    Campaign,
}

impl Preset {
    /// The name on the command line.
    pub fn parse(name: &str) -> Option<Preset> {
        Some(match name {
            "start" => Preset::Start,
            "pause" => Preset::Pause,
            "keys" => Preset::Keys,
            "graphics" => Preset::Graphics,
            "accessibility" => Preset::Accessibility,
            "sound" => Preset::Sound,
            "saves" => Preset::Saves,
            "skirmish" => Preset::Skirmish,
            "campaign" => Preset::Campaign,
            _ => return None,
        })
    }
}

/// How much of a sound row the test button (or, on the music row, its empty place) takes.
const TEST_WEIGHT: u8 = 2;

/// One button of the model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Control {
    pub text: String,
    pub item: Item,
    /// The current choice: it gets a ring.
    pub selected: bool,
    pub enabled: bool,
    /// How much of the width of its row it takes, against the other controls of the row.
    pub weight: u8,
    /// Player colours to show beside the text.
    pub swatches: Vec<[u8; 3]>,
    /// Takes its place in the row and nothing else: nothing is drawn and nothing answers a click. It
    /// keeps a row that has one control fewer than its neighbours (the music has no test button)
    /// lined up with them.
    pub blank: bool,
    /// With `selected`, the plate of a chosen map, whose row's name is drawn gold. Without it, the primary
    /// plate: the button of the screen that goes on (Start), so it is not one of two equal buttons.
    pub lit: bool,
    /// Plain text in its row: no plate, no hatching, left-aligned, in the body colour.
    pub plain: bool,
    /// In a footer, the button is `footer.wide_button_width_px` wide: its words do not fit the usual one.
    pub wide: bool,
}

impl Control {
    fn new(text: impl Into<String>, item: Item) -> Control {
        Control {
            text: text.into(),
            item,
            selected: false,
            enabled: true,
            weight: 1,
            swatches: Vec::new(),
            blank: false,
            lit: false,
            plain: false,
            wide: false,
        }
    }

    /// The place of a control that this row does not have, `weight` wide.
    fn gap(weight: u8) -> Control {
        Control {
            blank: true,
            enabled: false,
            weight,
            ..Control::new("", Item::Noop)
        }
    }

    fn wide(mut self) -> Control {
        self.wide = true;
        self
    }

    fn chosen(mut self, selected: bool) -> Control {
        self.selected = selected;
        self
    }

    fn weighted(mut self, weight: u8) -> Control {
        self.weight = weight;
        self
    }

    fn disabled(mut self) -> Control {
        self.enabled = false;
        self
    }

    fn lit(mut self, lit: bool) -> Control {
        self.lit = lit;
        self
    }

    fn plain(mut self) -> Control {
        self.plain = true;
        self.enabled = false;
        self
    }
}

/// One line of a settings page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Heading(String),
    Setting {
        label: String,
        controls: Vec<Control>,
    },
    /// A line of plain text.
    Note(String),
    /// An empty line: what keeps a heading from standing alone at the foot of a column.
    Spacer,
}

/// Cuts the rows of the key list into pages of `columns` columns of `rows_per_column` rows, filling a
/// column before the next. A heading that would be the last line of a column goes to the top of the
/// next one (an empty line fills its place), so no heading stands without the rows it is over.
pub fn paginate(rows: &[Row], rows_per_column: usize, columns: usize) -> Vec<Vec<Row>> {
    let per_column = rows_per_column.max(1);
    let per_page = per_column * columns.max(1);
    let mut pages: Vec<Vec<Row>> = Vec::new();
    let mut page: Vec<Row> = Vec::new();
    for row in rows {
        if matches!(row, Row::Heading(_))
            && per_column > 1
            && page.len() % per_column == per_column - 1
        {
            page.push(Row::Spacer);
        }
        if page.len() == per_page {
            pages.push(std::mem::take(&mut page));
        }
        page.push(row.clone());
    }
    if !page.is_empty() || pages.is_empty() {
        pages.push(page);
    }
    pages
}

/// What kind of screen it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A title and a list of buttons.
    Buttons,
    /// A title, tabs, a page of settings and a footer.
    Settings,
    /// A title, a list of rows (each a label and some buttons), a line under it and a footer (WP13.3b-1).
    List,
}

/// The line under a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    /// A refusal or a prompt, in the notice colour; else a hint.
    pub warn: bool,
}

/// What a screen shows, ready to be laid out and drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub kind: Kind,
    pub title: String,
    /// The buttons of a [`Kind::Buttons`] screen.
    pub buttons: Vec<Control>,
    /// The tabs of a settings screen.
    pub tabs: Vec<Control>,
    pub rows: Vec<Row>,
    /// Columns the rows are arranged in, top to bottom, left column first.
    pub columns: usize,
    /// The page has room for this many rows in a column whatever they are (so the panel does not
    /// change height as the pages of a long list are turned).
    pub rows_per_column: usize,
    /// The rows in a column of the tallest page of the settings (the key list): every page of the
    /// settings stands at the top that page would have, so the tabs do not move as they are clicked.
    pub rows_reserved: usize,
    /// The text of a row keeps `row.pad_px` off the edge of its band (the campaign, the map choice, the result of a
    /// mission; the list of saved games has no room for it).
    pub row_pad: bool,
    /// The width of the label column of the rows, when it is not the settings' (`row.label_px`): the list of
    /// saved games has short labels.
    pub label_px: Option<u16>,
    /// The width of the panel, when it is not the one of its kind: the result of a mission is narrower than a list.
    pub width_px: Option<u16>,
    pub notice: Option<Notice>,
    pub footer: Vec<Control>,
    /// The small picture of the chosen map, beside the rows of the setup screen (WP15.1b-2).
    pub preview: Option<Arc<MapPreview>>,
    /// The name of the map the picture shows, said below it when there is room.
    pub preview_name: Option<String>,
    /// The colours of the radar's dots the player has (`palette::minimap_dots`); `None` = the standard ones. The start
    /// places on the picture take them.
    pub dots: Option<Vec<sf_ui::Color>>,
    /// The bar under the title of the loading screen; the notice then stands between it and the buttons.
    pub progress: Option<Progress>,
}

/// How far the start of the game is: `done` of `of` parts, and where the mark is over the part that is being made, permille.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub done: u8,
    pub of: u8,
    pub mark: u16,
}

/// The menu state.
#[derive(Debug)]
pub struct Menu {
    look: &'static MenuLook,
    stack: Vec<Screen>,
    /// The staged scene stands behind the start menu (WP11.17d): set by the game.
    backdrop: bool,
    /// The action whose new key is awaited.
    capture: Option<Action>,
    keys_page: usize,
    /// What the last refused key said, until something else happens.
    notice: Option<String>,
    /// What a save or a load said, on a list of buttons, until the menu opens or closes again (WP13.3a).
    message: Option<Notice>,
    /// The rows of the list of saved games, as the game read them when the list opened (WP13.3b-1).
    saves: Vec<SaveRow>,
    /// The rows of the map list of the setup screen, as the game read them when it opened (WP15.1b-2).
    maps: Vec<MapRow>,
    /// The page of the map list the player turned to; `None` = the page of the chosen map.
    maps_page: Option<usize>,
    /// The campaign as the game handed it over when its screen opened (WP12.8-6): its title and its missions.
    campaign_title: String,
    /// The level the campaign's missions start at (WP12.8-9); for this session only.
    difficulty: sf_bridge::Difficulty,
    missions: Vec<MissionRow>,
    /// The mission the player chose on the screen; `None` = the one it opens with ([`Menu::chosen_mission`]).
    mission_pick: Option<usize>,
    /// The page of the missions the player turned to; `None` = the page of the chosen one.
    missions_page: Option<usize>,
    /// What is wrong with the progress file, for the line on the campaign screen.
    progress_trouble: Option<Trouble>,
    /// What the result screen shows.
    mission_end: Option<MissionEnd>,
    /// The game has no folder for saved games (no settings folder): the empty list says so.
    no_saves_folder: bool,
    /// The last match's file is in the saves folder (WP13.2c): set by the game, which reads the folder; the menu
    /// never does. The start menu's "Watch last game" is greyed out without it.
    last_match: bool,
    /// The row whose Delete was clicked once and waits for the second click.
    delete_ask: Option<usize>,
    settings: Settings,
    shipped: Bindings,
    live: Live,
    /// What the sound is with nothing chosen (`audio.ron`), and the `--ra-audio` folder of this run
    /// until the player touches the switch (WP11.5b).
    sound_base: SoundBase,
    cli_ra: Option<String>,
    /// What the loading screen shows ([`Menu::set_loading`]).
    loading: Progress,
}

impl Menu {
    /// A closed menu over `settings`, with `shipped` the bindings of `input.ron`.
    pub fn new(settings: Settings, shipped: Bindings) -> Menu {
        Menu::with_look(MenuLook::embedded(), settings, shipped)
    }

    /// Like [`Menu::new`] with another look (the tests').
    pub fn with_look(look: &'static MenuLook, settings: Settings, shipped: Bindings) -> Menu {
        Menu {
            look,
            stack: Vec::new(),
            backdrop: false,
            capture: None,
            keys_page: 0,
            notice: None,
            message: None,
            saves: Vec::new(),
            maps: Vec::new(),
            maps_page: None,
            campaign_title: String::new(),
            difficulty: sf_bridge::Difficulty::Normal,
            missions: Vec::new(),
            mission_pick: None,
            missions_page: None,
            progress_trouble: None,
            mission_end: None,
            no_saves_folder: false,
            last_match: false,
            delete_ask: None,
            settings,
            shipped,
            live: Live::default(),
            sound_base: SoundBase::default(),
            cli_ra: None,
            loading: Progress::default(),
        }
    }

    pub fn look(&self) -> &'static MenuLook {
        self.look
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The settings read from the file at the start.
    pub fn set_settings(&mut self, settings: Settings) {
        self.settings = settings;
    }

    /// What the sound is with nothing chosen (the numbers of `audio.ron`), and the folder `--ra-audio`
    /// gave, which wins over the saved Red Alert setting until the player touches the switch.
    pub fn set_sound_base(&mut self, base: SoundBase, cli_ra: Option<String>) {
        self.sound_base = base;
        self.cli_ra = cli_ra;
    }

    /// The volumes and the Red Alert setting the audio runs with now.
    pub fn sound_now(&self) -> SoundNow {
        self.settings
            .sound
            .resolve(&self.sound_base, self.cli_ra.as_deref())
    }

    /// The bindings of `input.ron`, as the game started with them.
    pub fn shipped(&self) -> &Bindings {
        &self.shipped
    }

    /// `input.ron` was read again (hot reload). The player's key overrides are checked against the
    /// new file; the ones it no longer allows are dropped, and the warning says which.
    pub fn set_shipped(&mut self, shipped: Bindings) -> Vec<String> {
        let said = self.settings.sanitize_keys(&shipped);
        self.shipped = shipped;
        said
    }

    pub fn set_live(&mut self, live: Live) {
        self.live = live;
    }

    /// A menu is open: the game behind it gets no input.
    /// Says whether the scene behind is the backdrop (WP11.17d).
    pub fn set_backdrop(&mut self, on: bool) {
        self.backdrop = on;
    }

    /// The start menu is at the bottom of the pile: what lies behind is no game of the player's, so it has no HUD.
    pub fn over_start(&self) -> bool {
        self.stack.first() == Some(&Screen::Start)
    }

    /// The backdrop's look, when the start menu itself is on top of the backdrop.
    pub fn backdrop_front(&self) -> Option<&'static Backdrop> {
        (self.backdrop && self.screen() == Some(Screen::Start)).then(Backdrop::embedded)
    }

    pub fn is_open(&self) -> bool {
        !self.stack.is_empty()
    }

    /// The screen on top.
    pub fn screen(&self) -> Option<Screen> {
        self.stack.last().copied()
    }

    /// The whole pile, bottom first.
    pub fn stack(&self) -> &[Screen] {
        &self.stack
    }

    /// The action whose new key is awaited, if any: the next key goes to [`Menu::handle`].
    pub fn capturing(&self) -> Option<Action> {
        self.capture
    }

    /// The start menu, over nothing else.
    pub fn open_start(&mut self) {
        self.stack = vec![Screen::Start];
        self.reset_transients();
    }

    /// How far the start of the game is, for the loading screen: `done` of `of` steps. `now_ms` is the clock of the frames,
    /// which moves the mark; it stands still with "Reduce motion".
    pub fn set_loading(&mut self, done: u8, of: u8, now_ms: u64) {
        let clock = (!self.settings.reduce_motion).then_some(now_ms);
        let mark = self.look.loading.bar.mark_at(clock);
        self.loading = Progress { done, of, mark };
    }

    /// A game was started before its ground can be drawn: the screen that waits for it, over nothing else.
    pub fn open_loading(&mut self) {
        self.stack = vec![Screen::Loading];
        self.reset_transients();
    }

    /// Esc in the game: the pause menu opens. Does nothing when a menu is open already.
    pub fn open_pause(&mut self) -> Vec<Outcome> {
        if self.is_open() {
            return Vec::new();
        }
        self.stack = vec![Screen::Pause];
        self.reset_transients();
        vec![Outcome::Paused]
    }

    /// Opens a settings page on the pause menu (for screenshots).
    pub fn open_settings(&mut self, page: Page) -> Vec<Outcome> {
        let out = self.open_pause();
        self.stack.push(Screen::Settings(page));
        self.reset_transients();
        out
    }

    /// Opens the menu `preset` names over the game: the pause menu, or a settings page on it; the
    /// start menu is the one that stands under a game that has not begun.
    pub fn open_preset(&mut self, preset: Preset) -> Vec<Outcome> {
        match preset {
            Preset::Start => {
                self.open_start();
                Vec::new()
            }
            Preset::Pause => self.open_pause(),
            Preset::Keys => self.open_settings(Page::Keys),
            Preset::Graphics => self.open_settings(Page::Graphics),
            Preset::Accessibility => self.open_settings(Page::Accessibility),
            Preset::Sound => self.open_settings(Page::Sound),
            Preset::Saves => {
                let mut out = self.open_pause();
                out.extend(self.open_saves());
                out
            }
            Preset::Skirmish => {
                self.open_start();
                self.open_skirmish()
            }
            Preset::Campaign => {
                self.open_start();
                self.open_campaign()
            }
        }
    }

    fn reset_transients(&mut self) {
        self.capture = None;
        self.keys_page = 0;
        self.notice = None;
        self.message = None;
        self.delete_ask = None;
    }

    /// The rows of the list of saved games, read by the game when the list opened or after a delete. Newest
    /// first; the menu never reads the folder itself.
    pub fn set_save_rows(&mut self, rows: Vec<SaveRow>) {
        self.saves = rows;
        self.delete_ask = None;
    }

    /// Whether the game has no folder for saved games at all: the empty list then says that instead of "none yet".
    pub fn set_no_saves_folder(&mut self, none: bool) {
        self.no_saves_folder = none;
    }

    /// Whether the last match's file exists (WP13.2c); the game tells the menu when it opens and when a write or a
    /// delete changed the folder.
    pub fn set_last_match(&mut self, present: bool) {
        self.last_match = present;
    }

    /// The row `index` of the list of saved games.
    pub fn save_row(&self, index: usize) -> Option<&SaveRow> {
        self.saves.get(index)
    }

    /// The rows of the list of saved games as they were read.
    pub fn save_rows(&self) -> &[SaveRow] {
        &self.saves
    }

    /// The row whose Delete waits for its second click.
    pub fn delete_asked(&self) -> Option<usize> {
        self.delete_ask
    }

    /// The setup screen of the match against the computer opens: the game reads the listing folder
    /// ([`Outcome::ListMaps`]) and hands the rows over.
    fn open_skirmish(&mut self) -> Vec<Outcome> {
        self.stack.push(Screen::Skirmish);
        self.reset_transients();
        self.maps.clear();
        self.maps_page = None;
        vec![Outcome::ListMaps]
    }

    /// The rows of the map list, read by the game when the setup screen opened; the menu never reads a folder.
    pub fn set_map_rows(&mut self, rows: Vec<MapRow>) {
        self.maps = rows;
    }

    pub fn map_rows(&self) -> &[MapRow] {
        &self.maps
    }

    pub fn map_row(&self, index: usize) -> Option<&MapRow> {
        self.maps.get(index)
    }

    /// The row the setup screen will start: the map the settings remember if it is listed and can be played, else
    /// the first row that can be played; `None` when there is none.
    pub fn chosen_map(&self) -> Option<usize> {
        self.settings
            .skirmish_map
            .as_deref()
            .and_then(|id| self.maps.iter().position(|r| r.id == id && r.is_ready()))
            .or_else(|| self.maps.iter().position(MapRow::is_ready))
    }

    /// The campaign screen opens over the start menu: the game reads the progress ([`Outcome::ListCampaign`]) and hands
    /// the missions over.
    pub fn open_campaign(&mut self) -> Vec<Outcome> {
        self.stack.push(Screen::Campaign);
        self.reset_transients();
        self.missions.clear();
        self.mission_pick = None;
        self.missions_page = None;
        self.progress_trouble = None;
        vec![Outcome::ListCampaign]
    }

    /// The missions of the campaign `title` and what is wrong with the progress file, if anything; the menu never reads
    /// a file.
    pub fn set_campaign(&mut self, title: &str, rows: Vec<MissionRow>, trouble: Option<Trouble>) {
        title.clone_into(&mut self.campaign_title);
        self.missions = rows;
        self.progress_trouble = trouble;
    }

    pub fn difficulty(&self) -> sf_bridge::Difficulty {
        self.difficulty
    }

    pub fn set_difficulty(&mut self, level: sf_bridge::Difficulty) {
        self.difficulty = level;
    }

    pub fn mission_rows(&self) -> &[MissionRow] {
        &self.missions
    }

    /// The mission the campaign screen has chosen: the player's pick, else the first that is open and not won, else the
    /// last that can be played again, else the first. A mission that cannot be started can be chosen, to read about it.
    pub fn chosen_mission(&self) -> Option<usize> {
        let rows = &self.missions;
        self.mission_pick
            .filter(|&i| i < rows.len())
            .or_else(|| rows.iter().position(|r| r.state == MissionState::Open))
            .or_else(|| rows.iter().rposition(MissionRow::startable))
            .or((!rows.is_empty()).then_some(0))
    }

    /// A mission of the campaign ended: its result opens over the game, which is held. Does nothing while another menu
    /// is open; the game asks again.
    pub fn open_mission_result(&mut self, end: MissionEnd) -> Vec<Outcome> {
        if self.is_open() {
            return Vec::new();
        }
        self.stack = vec![Screen::MissionResult];
        self.reset_transients();
        self.mission_end = Some(end);
        vec![Outcome::Paused]
    }

    /// From the result of a mission to the list: the start menu lies under it, as when it is opened there.
    fn campaign_over_start(&mut self) -> Vec<Outcome> {
        self.open_start();
        let mut out = vec![Outcome::MainMenu];
        out.extend(self.open_campaign());
        out
    }

    /// Opens the list of saved games on the screen that is open (the start or the pause menu).
    fn open_saves(&mut self) -> Vec<Outcome> {
        self.stack.push(Screen::Saves);
        self.reset_transients();
        self.saves.clear();
        vec![Outcome::ListSaves]
    }

    /// Says `text` on the list of buttons that is open (the pause or the start menu): what a save or a load did
    /// (WP13.3a). `warn` is a refusal, in the notice colour. Nothing when no menu is open, nor on the loading screen,
    /// which has a line of its own.
    pub fn say(&mut self, text: impl Into<String>, warn: bool) {
        if self.is_open() && self.screen() != Some(Screen::Loading) {
            self.message = Some(Notice {
                text: text.into(),
                warn,
            });
        }
    }

    /// A game was loaded over the menu: the menu closes. The new game was started by the loader; no outcome.
    pub fn close_over_load(&mut self) {
        self.close();
    }

    fn close(&mut self) {
        self.stack.clear();
        self.reset_transients();
    }

    /// Handles one event and says what the game has to do.
    pub fn handle(&mut self, event: Event) -> Vec<Outcome> {
        match event {
            Event::Escape => self.escape(),
            Event::Key(key) => self.key(key),
            Event::Click(item) => self.click(item),
        }
    }

    /// Esc: ends the wait for a key; else goes back from the settings; else closes the pause menu. The
    /// start menu has nothing under it, so it stays.
    fn escape(&mut self) -> Vec<Outcome> {
        if self.capture.take().is_some() {
            self.notice = None;
            return Vec::new();
        }
        match self.screen() {
            Some(Screen::Settings(_) | Screen::Saves | Screen::Skirmish | Screen::Campaign) => {
                self.stack.pop();
                self.reset_transients();
                Vec::new()
            }
            Some(Screen::Pause) => {
                self.close();
                vec![Outcome::Resumed]
            }
            Some(Screen::Loading) => {
                self.open_start();
                vec![Outcome::MainMenu]
            }
            // The mission is over: there is no game to go back to, so its result is left by a button.
            Some(Screen::Start | Screen::MissionResult) | None => Vec::new(),
        }
    }

    /// A key while one is awaited; any other time it is not the menu's.
    fn key(&mut self, key: KeyCode) -> Vec<Outcome> {
        let Some(action) = self.capture else {
            return Vec::new();
        };
        if key == KeyCode::Escape {
            return self.escape();
        }
        let words = &self.look.words;
        match self.settings.rebind(&self.shipped, action, key) {
            Ok(()) => {
                self.capture = None;
                self.notice = None;
                vec![Outcome::Changed(Change::Keys)]
            }
            Err(RebindError::Conflict(other)) => {
                // The player keeps pressing: the wait goes on.
                self.notice = Some(fill(
                    &words.keys_conflict,
                    &[
                        ("key", &key_name(key)),
                        ("action", &self.action_label(other)),
                    ],
                ));
                Vec::new()
            }
            // Escape never gets here (it ends the wait above) and the menu key is not in the list:
            // nothing to say, the wait is over.
            Err(RebindError::Reserved | RebindError::NotRebindable) => {
                self.capture = None;
                self.notice = None;
                Vec::new()
            }
        }
    }

    fn click(&mut self, item: Item) -> Vec<Outcome> {
        // With no menu open only the buttons under the banner of a decided match are live.
        if !self.is_open() && !matches!(item, Item::Restart | Item::MainMenu) {
            return Vec::new();
        }
        // A Delete waits for its second click only until anything else is clicked.
        if !matches!(item, Item::DeleteRow(_)) {
            self.delete_ask = None;
        }
        match item {
            Item::Noop => Vec::new(),
            Item::StartMatch => {
                self.close();
                vec![Outcome::StartMatch]
            }
            Item::StartAiMatch => self.open_skirmish(),
            Item::StartSkirmish => match self.chosen_map() {
                // Only on the setup screen, and only a map that can be played, whatever was clicked.
                Some(map) if self.screen() == Some(Screen::Skirmish) => {
                    let level = self.ai_level();
                    self.close();
                    vec![Outcome::StartSkirmish { map, level }]
                }
                _ => Vec::new(),
            },
            Item::PickMap(i) => match self.maps.get(i) {
                Some(row) if row.is_ready() => {
                    self.settings.skirmish_map = Some(row.id.clone());
                    vec![Outcome::Changed(Change::SkirmishMap)]
                }
                _ => Vec::new(),
            },
            Item::MapsPage(n) => {
                self.maps_page = Some(n);
                Vec::new()
            }
            Item::OpenCampaign => match self.screen() {
                Some(Screen::Start) => self.open_campaign(),
                Some(Screen::MissionResult) => self.campaign_over_start(),
                _ => Vec::new(),
            },
            Item::PickMission(i) => {
                if i < self.missions.len() {
                    self.mission_pick = Some(i);
                    self.message = None;
                }
                Vec::new()
            }
            Item::MissionsPage(n) => {
                self.missions_page = Some(n);
                Vec::new()
            }
            Item::StartMission => match self.chosen_mission() {
                // Only on the campaign screen, and only a mission that can be played, whatever was clicked.
                Some(mission)
                    if self.screen() == Some(Screen::Campaign)
                        && self.missions[mission].startable() =>
                {
                    self.close();
                    vec![Outcome::StartMission { mission }]
                }
                _ => Vec::new(),
            },
            Item::NextMission if self.screen() == Some(Screen::MissionResult) => {
                match self.mission_end.as_ref().and_then(|e| e.next) {
                    Some(mission) => {
                        self.close();
                        vec![Outcome::StartMission { mission }]
                    }
                    None => self.campaign_over_start(),
                }
            }
            Item::NextMission => Vec::new(),
            Item::CycleDifficulty => {
                self.difficulty = self.difficulty.next();
                Vec::new()
            }
            Item::CycleAiLevel => {
                let next = AiLevels::embedded().next_after(self.ai_level()).to_owned();
                self.settings.ai_level = Some(next);
                vec![Outcome::Changed(Change::AiLevel)]
            }
            Item::StartSandbox => {
                self.close();
                vec![Outcome::StartSandbox]
            }
            Item::Resume => {
                self.close();
                vec![Outcome::Resumed]
            }
            Item::QuickSave => vec![Outcome::QuickSave],
            Item::OpenSaves => self.open_saves(),
            Item::LoadRow(i) => match self.saves.get(i) {
                // Only a row that can be loaded, whatever was clicked.
                Some(row) if row_actions(row.kind, row.status).contains(&RowAction::Load) => {
                    vec![Outcome::LoadSave(i)]
                }
                _ => Vec::new(),
            },
            Item::WatchRow(i) => match self.saves.get(i) {
                // Only a row that can be watched, whatever was clicked.
                Some(row) if row_actions(row.kind, row.status).contains(&RowAction::Watch) => {
                    vec![Outcome::WatchSave(i)]
                }
                _ => Vec::new(),
            },
            // Greyed out without the file: a click that is made anyway does nothing.
            Item::WatchLast if self.last_match && self.screen() == Some(Screen::Start) => {
                vec![Outcome::WatchLast]
            }
            Item::WatchLast => Vec::new(),
            Item::DeleteRow(i) => {
                if i >= self.saves.len() {
                    Vec::new()
                } else if self.delete_ask == Some(i) {
                    self.delete_ask = None;
                    vec![Outcome::DeleteSave(i)]
                } else {
                    self.delete_ask = Some(i);
                    Vec::new()
                }
            }
            Item::Restart => {
                self.close();
                vec![Outcome::Restart]
            }
            Item::MainMenu => {
                self.open_start();
                vec![Outcome::MainMenu]
            }
            Item::Quit => vec![Outcome::Quit],
            Item::OpenSettings => {
                self.stack.push(Screen::Settings(Page::Keys));
                self.reset_transients();
                Vec::new()
            }
            Item::Back => {
                // Back always leaves the page, also while a key is awaited.
                if matches!(
                    self.screen(),
                    Some(Screen::Settings(_) | Screen::Saves | Screen::Skirmish | Screen::Campaign)
                ) {
                    self.stack.pop();
                }
                self.reset_transients();
                Vec::new()
            }
            Item::Page(page) => {
                if let Some(top) = self.stack.last_mut()
                    && matches!(top, Screen::Settings(_))
                {
                    *top = Screen::Settings(page);
                }
                self.reset_transients();
                Vec::new()
            }
            Item::KeysPage(n) => {
                self.keys_page = n;
                self.capture = None;
                self.notice = None;
                Vec::new()
            }
            Item::Rebind(action) => {
                self.capture = Some(action);
                self.notice = None;
                Vec::new()
            }
            Item::ResetKey(action) => {
                self.settings.reset_key(action);
                self.capture = None;
                self.notice = None;
                vec![Outcome::Changed(Change::Keys)]
            }
            Item::ResetAllKeys => {
                self.settings.reset_all_keys();
                self.capture = None;
                self.notice = None;
                vec![Outcome::Changed(Change::Keys)]
            }
            Item::SetWindow(mode) => {
                self.settings.window = mode;
                vec![Outcome::Changed(Change::Window)]
            }
            Item::SetFrameCap(cap) => {
                self.settings.frame_cap = cap;
                vec![Outcome::Changed(Change::FrameCap)]
            }
            Item::SetVsync(on) => {
                self.settings.vsync = on;
                vec![Outcome::Changed(Change::Vsync)]
            }
            Item::SetUiScale(i) => match self.look.ui_scales.get(i) {
                Some(&scale) => {
                    self.settings.ui_scale = scale;
                    vec![Outcome::Changed(Change::UiScale)]
                }
                None => Vec::new(),
            },
            Item::SetPalette(choice) => {
                self.settings.palette = choice;
                vec![Outcome::Changed(Change::Palette)]
            }
            Item::SetReduceMotion(on) => {
                self.settings.reduce_motion = on;
                vec![Outcome::Changed(Change::ReduceMotion)]
            }
            Item::SetHudEdges(edges) => {
                self.settings.hud_edges = edges;
                vec![Outcome::Changed(Change::HudEdges)]
            }
            Item::SetVolume(which, percent) => {
                self.settings.sound.set_volume(which, percent);
                vec![Outcome::Changed(Change::Volume(which))]
            }
            Item::TestVolume(which) => vec![Outcome::PlayTest(which)],
            Item::SetRaAudio(on) => {
                // The folder in use (the one of `--ra-audio` this run, else the saved one) is kept with
                // the switch: the only way the player's own path gets saved. The command line has given
                // way from here on.
                let path = self.sound_now().ra.path;
                self.cli_ra = None;
                self.settings.sound.ra_enabled = Some(on);
                self.settings.sound.ra_path = (!path.is_empty()).then_some(path);
                vec![Outcome::Changed(Change::RaAudio)]
            }
        }
    }

    /// The level the computer opponent plays at: the player's choice, the default when none was made or
    /// the saved one is no longer shipped. Always one of `ai_levels.ron`, as a `'static` name the
    /// outcome can carry.
    pub fn ai_level(&self) -> &'static str {
        let levels = AiLevels::embedded();
        levels.or_default(self.settings.ai_level.as_deref())
    }

    /// The label of `action` in the key list, or its name when it is not there.
    fn action_label(&self, action: Action) -> String {
        self.look
            .key_groups
            .iter()
            .flat_map(|g| &g.rows)
            .find(|r| r.action == action)
            .map_or_else(|| format!("{action:?}"), |r| r.label.clone())
    }

    /// What to draw for the screen on top, `None` when no menu is open. `fit` is how much of the key
    /// list the window holds (`menu_view::fit`).
    pub fn model(&self, fit: Fit) -> Option<Model> {
        let words = &self.look.words;
        let mut model = match self.screen()? {
            Screen::Start => Model::buttons(
                &words.game_title,
                vec![
                    Control::new(&self.look.campaign.open, Item::OpenCampaign),
                    Control::new(&words.start_match, Item::StartMatch),
                    Control::new(&words.start_ai_match, Item::StartAiMatch),
                    Control::new(
                        fill(
                            &words.ai_level,
                            &[("level", words.ai_level_name(self.ai_level()))],
                        ),
                        Item::CycleAiLevel,
                    ),
                    Control::new(&words.start_sandbox, Item::StartSandbox),
                    Control::new(&words.load_game, Item::OpenSaves),
                    Control::new(&words.watch_last, Item::WatchLast).disabled_if(!self.last_match),
                    Control::new(&words.settings, Item::OpenSettings),
                    Control::new(&words.quit, Item::Quit),
                ],
            ),
            Screen::Pause => Model::buttons(
                &words.paused_title,
                vec![
                    Control::new(&words.resume, Item::Resume),
                    Control::new(&words.quick_save, Item::QuickSave),
                    Control::new(&words.load_game, Item::OpenSaves),
                    Control::new(&words.restart, Item::Restart),
                    Control::new(&words.settings, Item::OpenSettings),
                    Control::new(&words.main_menu, Item::MainMenu),
                    Control::new(&words.quit, Item::Quit),
                ],
            ),
            Screen::Settings(page) => self.settings_model(page, fit),
            Screen::Saves => self.saves_model(fit),
            Screen::Skirmish => self.skirmish_model(fit),
            Screen::Campaign => self.campaign_model(fit),
            Screen::MissionResult => self.mission_result_model(fit),
            Screen::Loading => {
                let look = &self.look.loading;
                let back = vec![Control::new(&words.back, Item::MainMenu)];
                let mut model = Model::buttons(&look.title, back);
                model.notice = Some(Notice {
                    text: look.line.clone(),
                    warn: false,
                });
                model.progress = Some(self.loading);
                model
            }
        };
        if matches!(model.kind, Kind::Buttons | Kind::List) {
            model.notice = self.message.clone().or(model.notice.take());
        }
        Some(model)
    }

    /// The list of saved games (WP13.3b-1): a row for each file, its label, the match with level and game time,
    /// when it was written, then its buttons from [`row_actions`], or the status that takes Load's place.
    fn saves_model(&self, fit: Fit) -> Model {
        let w = &self.look.words;
        let mut model = Model {
            kind: Kind::List,
            title: w.saves_title.clone(),
            buttons: Vec::new(),
            tabs: Vec::new(),
            rows: Vec::new(),
            columns: 1,
            rows_per_column: 0,
            rows_reserved: 0,
            row_pad: false,
            label_px: Some(self.look.saves.list.label_px),
            width_px: None,
            notice: None,
            footer: vec![Control::new(&w.back, Item::Back)],
            preview: None,
            preview_name: None,
            dots: None,
            progress: None,
        };
        if self.saves.is_empty() {
            model.rows.push(Row::Note(if self.no_saves_folder {
                w.save_no_folder.clone()
            } else {
                w.saves_empty.clone()
            }));
            return model;
        }
        // The window holds this many rows; a longer list says how many it leaves out.
        let room = fit.rows.max(2);
        let shown = if self.saves.len() > room {
            room - 1
        } else {
            self.saves.len()
        };
        for (i, row) in self.saves.iter().enumerate().take(shown) {
            model.rows.push(self.save_row_model(i, row));
        }
        if shown < self.saves.len() {
            model.rows.push(Row::Note(fill(
                &w.saves_more,
                &[("count", &(self.saves.len() - shown).to_string())],
            )));
        }
        model
    }

    /// The setup screen (WP15.1b-2): the computer level, the maps (a page of them when the window holds fewer rows
    /// than there are maps), Start and Back, and the picture of the chosen map when the window is wide and high
    /// enough. A map that cannot be played shows its reason and has no button.
    fn skirmish_model(&self, fit: Fit) -> Model {
        let w = &self.look.words;
        let k = &self.look.skirmish;
        let chosen = self.chosen_map();
        let level = Row::Setting {
            label: k.level_label.clone(),
            controls: vec![Control::new(
                w.ai_level_name(self.ai_level()),
                Item::CycleAiLevel,
            )],
        };
        let mut rows = vec![level];
        let n = self.maps.len();
        // The level takes a row. If the maps do not all fit, the page buttons take one too.
        let room = fit.rows.max(3);
        let (per_page, pages) = if n < room {
            (n.max(1), 1)
        } else {
            let per_page = (room - 2).max(1);
            (per_page, n.div_ceil(per_page))
        };
        let page = self
            .maps_page
            .unwrap_or_else(|| chosen.map_or(0, |c| c / per_page))
            .min(pages - 1);
        if n == 0 {
            rows.push(Row::Note(k.empty.clone()));
        }
        for (i, row) in self
            .maps
            .iter()
            .enumerate()
            .skip(page * per_page)
            .take(per_page)
        {
            rows.push(self.map_row_model(i, row, chosen == Some(i)));
        }
        if pages > 1 {
            rows.push(Row::Setting {
                label: fill(
                    &k.page,
                    &[
                        ("page", &(page + 1).to_string()),
                        ("pages", &pages.to_string()),
                    ],
                ),
                controls: vec![
                    Control::new(&k.prev, Item::MapsPage(page.saturating_sub(1)))
                        .disabled_if(page == 0),
                    Control::new(&k.next, Item::MapsPage(page + 1)).disabled_if(page + 1 >= pages),
                ],
            });
        }
        let wide = fit.columns >= 2 && fit.rows >= usize::from(k.preview.min_rows);
        let preview = chosen
            .filter(|_| wide)
            .and_then(|c| self.maps[c].info())
            .map(|info| Arc::clone(&info.preview));
        let preview_name = preview
            .as_ref()
            .and_then(|_| chosen.map(|c| self.maps[c].name.clone()));
        Model {
            kind: Kind::List,
            title: k.title.clone(),
            buttons: Vec::new(),
            tabs: Vec::new(),
            // The panel keeps its height from page to page: the level, a full page of maps and the page row.
            rows_per_column: if pages > 1 { per_page + 2 } else { 0 },
            rows,
            columns: 1,
            rows_reserved: 0,
            row_pad: true,
            label_px: Some(k.label_px),
            width_px: None,
            notice: chosen.is_none().then(|| Notice {
                text: k.none_playable.clone(),
                warn: true,
            }),
            footer: vec![
                Control::new(&k.start, Item::StartSkirmish)
                    .lit(chosen.is_some())
                    .disabled_if(chosen.is_none()),
                Control::new(&w.back, Item::Back),
            ],
            preview,
            preview_name,
            dots: crate::palette::minimap_dots(self.settings.palette),
            progress: None,
        }
    }

    /// One map of the setup screen: its name, what it says of itself and the button that chooses it, or why it
    /// cannot be played.
    fn map_row_model(&self, index: usize, row: &MapRow, chosen: bool) -> Row {
        let k = &self.look.skirmish;
        let controls = match row.info() {
            Some(info) => {
                let size = fill(
                    &k.size,
                    &[
                        ("w", &info.cells.0.to_string()),
                        ("h", &info.cells.1.to_string()),
                    ],
                );
                let text = fill(
                    &k.info,
                    &[("size", &size), ("players", &info.players.to_string())],
                );
                vec![
                    Control::new(text, Item::Noop)
                        .plain()
                        .weighted(k.info_weight),
                    Control::new(
                        if chosen { &k.chosen } else { &k.choose },
                        Item::PickMap(index),
                    )
                    .chosen(chosen)
                    .lit(chosen)
                    .weighted(k.choose_weight),
                ]
            }
            None => {
                // The reason is for the log (`map_list` writes it to stderr), never for the player's screen: it
                // names files of the player's computer.
                vec![
                    Control::new(&k.broken, Item::Noop)
                        .plain()
                        .weighted(k.info_weight + k.choose_weight),
                ]
            }
        };
        Row::Setting {
            label: row.name.clone(),
            controls,
        }
    }

    /// The campaign screen (WP12.8-6): the missions in order (a page of them when the window is too low), under them
    /// the name of the chosen one and the line it is about, Start and Back.
    fn campaign_model(&self, fit: Fit) -> Model {
        let k = &self.look.campaign;
        let chosen = self.chosen_mission();
        let startable = chosen.is_some_and(|c| self.missions[c].startable());
        let n = self.missions.len();
        // What stands under the missions: two rows of room for the line about the chosen one (it wraps), one in a very
        // low window, and its name as a heading only where all missions fit with it.
        let room = fit.rows.max(3);
        let about = if room < 5 { 1 } else { 2 };
        let (per_page, pages) = if n + about <= room {
            (n.max(1), 1)
        } else {
            let per_page = room.saturating_sub(1 + about).max(1);
            (per_page, n.div_ceil(per_page))
        };
        let headed = pages == 1 && n + about < room;
        let page = self
            .missions_page
            .unwrap_or_else(|| chosen.map_or(0, |c| c / per_page))
            .min(pages - 1);
        let mut rows = Vec::new();
        for (i, row) in self
            .missions
            .iter()
            .enumerate()
            .skip(page * per_page)
            .take(per_page)
        {
            rows.push(self.mission_row_model(i, row, chosen == Some(i)));
        }
        if pages > 1 {
            // A short last page keeps the page row where it was.
            while rows.len() < per_page {
                rows.push(Row::Spacer);
            }
            rows.push(Row::Setting {
                label: fill(
                    &k.page,
                    &[
                        ("page", &(page + 1).to_string()),
                        ("pages", &pages.to_string()),
                    ],
                ),
                controls: vec![
                    Control::new(&k.prev, Item::MissionsPage(page.saturating_sub(1)))
                        .disabled_if(page == 0),
                    Control::new(&k.next, Item::MissionsPage(page + 1))
                        .disabled_if(page + 1 >= pages),
                ],
            });
        }
        if let Some(c) = chosen {
            if headed {
                rows.push(Row::Heading(self.mission_name(c, &self.missions[c].title)));
            }
            rows.push(Row::Note(self.missions[c].about.clone()));
        }
        let warn = |text: &str| Notice {
            text: text.to_owned(),
            warn: true,
        };
        let notice = match self.progress_trouble {
            Some(Trouble::Broken) => Some(warn(&k.progress_broken)),
            Some(Trouble::Newer) => Some(warn(&k.progress_newer)),
            Some(Trouble::Unreadable) => Some(warn(&k.progress_unreadable)),
            Some(Trouble::Unsaved) => Some(warn(&k.progress_unsaved)),
            None => (!self.missions.iter().any(MissionRow::startable)).then(|| Notice {
                text: k.none_playable.clone(),
                warn: false,
            }),
        };
        Model {
            kind: Kind::List,
            title: fill(&k.title, &[("campaign", &self.campaign_title)]),
            buttons: Vec::new(),
            tabs: Vec::new(),
            // The panel keeps its height whatever is chosen and whatever page is shown.
            rows_per_column: per_page + usize::from(pages > 1) + usize::from(headed) + about,
            rows,
            columns: 1,
            rows_reserved: 0,
            row_pad: true,
            label_px: Some(k.label_px),
            width_px: None,
            notice,
            footer: vec![
                // Start has the lit plate, so it is not one of two equal buttons.
                Control::new(&k.start, Item::StartMission)
                    .lit(startable)
                    .disabled_if(!startable),
                Control::new(
                    fill(
                        &k.difficulty,
                        &[("level", k.difficulty_name(self.difficulty))],
                    ),
                    Item::CycleDifficulty,
                )
                .wide(),
                Control::new(&self.look.words.back, Item::Back),
            ],
            preview: None,
            preview_name: None,
            dots: None,
            progress: None,
        }
    }

    /// `3. The North Road`.
    fn mission_name(&self, index: usize, title: &str) -> String {
        fill(
            &self.look.campaign.mission,
            &[("n", &(index + 1).to_string()), ("title", title)],
        )
    }

    /// One mission of the campaign screen: its name, its place, how it stands and the button that chooses it.
    fn mission_row_model(&self, index: usize, row: &MissionRow, chosen: bool) -> Row {
        let k = &self.look.campaign;
        let state = match row.state {
            MissionState::NotBuilt => &k.not_built,
            MissionState::Broken => &k.broken,
            MissionState::Locked => &k.locked,
            MissionState::Open => &k.available,
            MissionState::Done => &k.done,
        };
        Row::Setting {
            label: self.mission_name(index, &row.title),
            controls: vec![
                Control::new(&row.place, Item::Noop)
                    .plain()
                    .weighted(k.place_weight),
                Control::new(state, Item::Noop)
                    .plain()
                    .weighted(k.state_weight),
                Control::new(
                    if chosen { &k.chosen } else { &k.choose },
                    Item::PickMission(index),
                )
                .chosen(chosen)
                .lit(chosen)
                .weighted(k.choose_weight),
            ],
        }
    }

    /// The result of a mission (WP12.8-6): won or lost, the mission's closing line, the time and the losses. The button
    /// that goes on has the lit plate: Continue after a win, Try again after a loss.
    fn mission_result_model(&self, fit: Fit) -> Model {
        let k = &self.look.campaign.result;
        let words = &self.look.words;
        let mut model = Model {
            kind: Kind::List,
            width_px: Some(k.width_px),
            label_px: Some(k.label_px),
            row_pad: true,
            ..Model::buttons("", Vec::new())
        };
        let Some(end) = &self.mission_end else {
            return model;
        };
        model.title = if end.won { &k.won } else { &k.lost }.clone();
        let closing =
            end.closing
                .as_ref()
                .unwrap_or(if end.won { &k.won_line } else { &k.lost_line });
        let (own, enemy) = (end.own_losses.to_string(), end.enemy_losses.to_string());
        // Below six rows of room the facts share one line and the mission's name goes.
        if fit.rows < 6 {
            model.rows = vec![
                Row::Note(closing.clone()),
                Row::Note(fill(
                    &k.short,
                    &[("time", &end.time), ("own", &own), ("enemy", &enemy)],
                )),
            ];
        } else {
            let fact = |label: &str, value: &str| Row::Setting {
                label: label.to_owned(),
                controls: vec![Control::new(value, Item::Noop).plain()],
            };
            model.rows = vec![
                Row::Heading(end.title.clone()),
                Row::Note(closing.clone()),
                fact(&k.time, &end.time),
                fact(&k.own_losses, &own),
                fact(&k.enemy_losses, &enemy),
            ];
        }
        model.notice = end.unsaved.then(|| Notice {
            text: self.look.campaign.progress_unsaved.clone(),
            warn: true,
        });
        let again = Control::new(&k.again, Item::Restart);
        let main_menu = Control::new(&words.main_menu, Item::MainMenu);
        model.footer = if end.won {
            vec![
                Control::new(&k.forward, Item::NextMission).lit(true),
                again,
                main_menu,
            ]
        } else {
            vec![
                again.lit(true),
                Control::new(&k.missions, Item::OpenCampaign),
                main_menu,
            ]
        };
        model
    }

    /// One row of the list: label, match, date, and the buttons.
    fn save_row_model(&self, index: usize, row: &SaveRow) -> Row {
        let w = &self.look.words;
        let list = &self.look.saves.list;
        let info = row.info.as_ref().map_or_else(
            || w.saves_no_info.clone(),
            |i| {
                let level = i.ai_level.as_deref().map_or(w.saves_no_ai.as_str(), |l| {
                    sf_bridge::Difficulty::from_tag(l).map_or_else(
                        || w.ai_level_name(l),
                        |d| self.look.campaign.difficulty_name(d),
                    )
                });
                fill(
                    &w.saves_info,
                    &[
                        ("match", i.match_stem()),
                        ("level", level),
                        ("time", &game_time(i.tick)),
                    ],
                )
            },
        );
        let when = row.modified.map_or_else(
            || w.saves_no_info.clone(),
            |t| {
                let (date, time) = utc_date_time(t);
                fill(&w.saves_when, &[("date", &date), ("time", &time)])
            },
        );
        let mut controls = vec![
            Control::new(info, Item::Noop)
                .disabled()
                .weighted(list.info_weight),
            Control::new(when, Item::Noop)
                .disabled()
                .weighted(list.when_weight),
        ];
        let asking = self.delete_ask == Some(index);
        let status = match row.status {
            RowStatus::Ok if row.kind == FileKind::LastMatch => &w.saves_replay_only,
            RowStatus::Ok => &w.saves_no_info,
            RowStatus::Older => &w.saves_status_older,
            RowStatus::Newer => &w.saves_status_newer,
            RowStatus::Damaged => &w.saves_status_damaged,
            RowStatus::MatchMissing => &w.saves_status_missing,
        };
        let actions = row_actions(row.kind, row.status);
        // The place before Delete is Load, or, for a row that cannot be loaded, what is wrong with it. While
        // Delete is asked for, it says so instead.
        if asking {
            controls.push(
                Control::new(&w.saves_delete_ask, Item::Noop)
                    .disabled()
                    .weighted(list.action_weight),
            );
        } else if !actions.contains(&RowAction::Load) {
            // A file that cannot be loaded says why: damaged, another version, or "replay only" (WP13.2c).
            controls.push(
                Control::new(status, Item::Noop)
                    .disabled()
                    .weighted(list.action_weight),
            );
        }
        // Every row has five places, so that the columns line up: a row that cannot be watched (or is asking for
        // Delete) keeps the place of Watch from start empty.
        if asking || !actions.contains(&RowAction::Watch) {
            controls.push(Control::gap(list.watch_weight));
        }
        for action in actions {
            match action {
                RowAction::Load if !asking => controls.push(
                    Control::new(&w.saves_load, Item::LoadRow(index)).weighted(list.action_weight),
                ),
                RowAction::Load => {}
                RowAction::Watch if !asking => controls.push(
                    Control::new(&w.saves_watch, Item::WatchRow(index)).weighted(list.watch_weight),
                ),
                RowAction::Watch => {}
                RowAction::Delete => {
                    let text = if asking {
                        &w.saves_delete_yes
                    } else {
                        &w.saves_delete
                    };
                    controls.push(
                        Control::new(text, Item::DeleteRow(index))
                            .chosen(asking)
                            .weighted(list.delete_weight),
                    );
                }
            }
        }
        Row::Setting {
            label: row.label.clone(),
            controls,
        }
    }

    fn settings_model(&self, page: Page, fit: Fit) -> Model {
        let w = &self.look.words;
        let s = &self.settings;
        let tab_text = |p: Page| match p {
            Page::Keys => &w.tab_keys,
            Page::Graphics => &w.tab_graphics,
            Page::Accessibility => &w.tab_accessibility,
            Page::Sound => &w.tab_sound,
        };
        let tabs = Page::ALL
            .into_iter()
            .map(|p| Control::new(tab_text(p), Item::Page(p)).chosen(p == page))
            .collect();
        let back = Control::new(&w.back, Item::Back);
        let mut model = Model {
            kind: Kind::Settings,
            title: w.settings_title.clone(),
            buttons: Vec::new(),
            tabs,
            rows: Vec::new(),
            columns: 1,
            rows_per_column: 0,
            rows_reserved: self.keys_rows_per_column(fit),
            row_pad: false,
            label_px: None,
            width_px: None,
            notice: None,
            footer: vec![back],
            preview: None,
            preview_name: None,
            dots: None,
            progress: None,
        };
        match page {
            Page::Keys => self.keys_page_model(&mut model, fit),
            Page::Graphics => {
                let setting = |label: &str, controls: Vec<Control>| Row::Setting {
                    label: label.to_owned(),
                    controls,
                };
                model.rows = vec![
                    setting(
                        &w.window,
                        vec![
                            Control::new(&w.windowed, Item::SetWindow(WindowMode::Windowed))
                                .chosen(!self.live.fullscreen),
                            Control::new(&w.borderless, Item::SetWindow(WindowMode::Borderless))
                                .chosen(self.live.fullscreen),
                        ],
                    ),
                    setting(
                        &w.frame_cap,
                        self.look
                            .frame_caps
                            .iter()
                            .map(|&cap| {
                                let text = cap.map_or_else(
                                    || w.frame_cap_off.clone(),
                                    |hz| fill(&w.frame_cap_hz, &[("hz", &hz.to_string())]),
                                );
                                Control::new(text, Item::SetFrameCap(cap))
                                    .chosen(s.frame_cap == cap)
                            })
                            .collect(),
                    ),
                    setting(
                        &w.vsync,
                        vec![
                            Control::new(&w.on, Item::SetVsync(true)).chosen(s.vsync),
                            Control::new(&w.off, Item::SetVsync(false)).chosen(!s.vsync),
                        ],
                    ),
                ];
            }
            Page::Accessibility => {
                let standard = standard_swatches();
                let blind = Palette::embedded()
                    .players
                    .iter()
                    .map(|c| [c.srgb.0, c.srgb.1, c.srgb.2])
                    .collect::<Vec<_>>();
                let mut standard_button = Control::new(
                    &w.palette_standard,
                    Item::SetPalette(PaletteChoice::Standard),
                )
                .chosen(s.palette == PaletteChoice::Standard);
                standard_button.swatches = standard;
                let mut blind_button = Control::new(
                    &w.palette_colour_blind,
                    Item::SetPalette(PaletteChoice::ColourBlind),
                )
                .chosen(s.palette == PaletteChoice::ColourBlind);
                blind_button.swatches = blind;
                model.rows = vec![
                    Row::Setting {
                        label: w.ui_scale.clone(),
                        controls: self
                            .look
                            .ui_scales
                            .iter()
                            .enumerate()
                            .map(|(i, &scale)| {
                                let percent = (scale * 100.0).round() as i64;
                                Control::new(
                                    fill(&w.ui_scale_percent, &[("percent", &percent.to_string())]),
                                    Item::SetUiScale(i),
                                )
                                .chosen(scale == s.ui_scale)
                            })
                            .collect(),
                    },
                    Row::Setting {
                        label: w.player_colours.clone(),
                        controls: vec![standard_button, blind_button],
                    },
                    Row::Setting {
                        label: w.hud_position.clone(),
                        controls: vec![
                            Control::new(&w.hud_centred, Item::SetHudEdges(false))
                                .chosen(!s.hud_edges),
                            Control::new(&w.hud_edges, Item::SetHudEdges(true)).chosen(s.hud_edges),
                        ],
                    },
                    // Last, so no row above it moves (WP11.17m-3).
                    Row::Setting {
                        label: w.reduce_motion.clone(),
                        controls: vec![
                            Control::new(&w.off, Item::SetReduceMotion(false))
                                .chosen(!s.reduce_motion),
                            Control::new(&w.on, Item::SetReduceMotion(true))
                                .chosen(s.reduce_motion),
                        ],
                    },
                ];
            }
            Page::Sound => {
                // The volumes stand in the left column and the Red Alert audio in the right one, so the
                // page is no taller than a screen of the key list; a narrow window has one column.
                model.rows = self.sound_rows();
                if fit.columns > 1 {
                    model.columns = fit.columns.min(2);
                    model.rows_per_column = SOUND_VOLUME_ROWS;
                }
                // Room for the wrapped lines of the right column.
                let need = if model.columns > 1 {
                    SOUND_VOLUME_ROWS + 2
                } else {
                    model.rows.len() + 3
                };
                model.rows_reserved = model.rows_reserved.max(need);
            }
        }
        model
    }

    /// The sound page (WP11.5b): a row of `-`, the value, `+` and a test button for each volume, then
    /// the original Red Alert audio switch with its folder and what became of reading it.
    fn sound_rows(&self) -> Vec<Row> {
        let w = &self.look.words;
        let now = self.sound_now();
        let mut rows = vec![Row::Heading(w.sound_volumes.clone())];
        for which in Volume::ALL {
            let (label, linear) = match which {
                Volume::Master => (&w.sound_master, now.mix.master),
                Volume::Music => (&w.sound_music, now.mix.music),
                Volume::Effects => (&w.sound_effects, now.mix.effects),
                Volume::Voices => (&w.sound_voices, now.mix.voices),
            };
            let percent = percent_of(linear);
            let mut controls = vec![
                Control::new(&w.sound_less, Item::SetVolume(which, step_down(percent)))
                    .disabled_if(percent == 0),
                Control::new(
                    fill(&w.sound_percent, &[("percent", &percent.to_string())]),
                    Item::Noop,
                )
                .disabled()
                .weighted(2),
                Control::new(&w.sound_more, Item::SetVolume(which, step_up(percent)))
                    .disabled_if(percent >= 100),
            ];
            // The music has no test sound: there is no CC0 music to play, and the running music
            // follows the slider at once. Its row keeps the place of the button, so that its `-`,
            // value and `+` are as wide as, and under, those of the other rows.
            controls.push(if which == Volume::Music {
                Control::gap(TEST_WEIGHT)
            } else {
                Control::new(&w.sound_test, Item::TestVolume(which)).weighted(TEST_WEIGHT)
            });
            rows.push(Row::Setting {
                label: label.clone(),
                controls,
            });
        }
        rows.push(Row::Heading(w.sound_ra_heading.clone()));
        rows.push(Row::Setting {
            label: w.sound_ra_switch.clone(),
            controls: vec![
                Control::new(&w.on, Item::SetRaAudio(true)).chosen(now.ra.enabled),
                Control::new(&w.off, Item::SetRaAudio(false)).chosen(!now.ra.enabled),
            ],
        });
        let folder = if now.ra.path.is_empty() {
            w.sound_ra_folder_none.as_str()
        } else {
            now.ra.path.as_str()
        };
        rows.push(Row::Note(fill(&w.sound_ra_folder, &[("path", folder)])));
        rows.push(Row::Note(w.sound_ra_hint.clone()));
        if now.ra.enabled {
            let line = if now.ra.path.trim().is_empty() {
                w.sound_ra_no_folder.clone()
            } else {
                match self.live.ra {
                    RaLoad::Off | RaLoad::Loading => w.sound_ra_loading.clone(),
                    RaLoad::Ready { found: 0, .. } => {
                        fill(&w.sound_ra_not_found, &[("path", now.ra.path.trim())])
                    }
                    RaLoad::Ready { mapped, .. } => {
                        fill(&w.sound_ra_found, &[("count", &mapped.to_string())])
                    }
                }
            };
            rows.push(Row::Note(line));
        }
        rows
    }

    /// The rows of the key list, all pages.
    fn key_rows(&self) -> Vec<Row> {
        let w = &self.look.words;
        let k = &self.look.keys;
        let effective = self.settings.effective_bindings(&self.shipped);
        let mut rows = Vec::new();
        for group in &self.look.key_groups {
            rows.push(Row::Heading(group.title.clone()));
            for row in &group.rows {
                let waiting = self.capture == Some(row.action);
                let shown = if waiting {
                    w.keys_capture.clone()
                } else {
                    primary_key_name(&effective, row.action).unwrap_or_else(|| {
                        effective
                            .for_action(row.action)
                            .first()
                            .map_or_else(String::new, binding_name)
                    })
                };
                let changed = self.settings.keys.contains_key(&row.action);
                rows.push(Row::Setting {
                    label: row.label.clone(),
                    controls: vec![
                        Control::new(shown, Item::Rebind(row.action))
                            .chosen(waiting)
                            .weighted(k.key_weight),
                        // Nothing to reset while the key is the shipped one.
                        {
                            let mut reset = Control::new(&w.keys_reset, Item::ResetKey(row.action))
                                .weighted(k.reset_weight);
                            reset.enabled = changed;
                            reset
                        },
                    ],
                });
            }
        }
        // The menu key: shown, and fixed.
        rows.push(Row::Setting {
            label: w.keys_menu_row.clone(),
            controls: vec![
                Control::new(&k.fixed_key, Item::Noop)
                    .disabled()
                    .weighted(k.key_weight),
            ],
        });
        rows
    }

    /// The rows in a column of a page of the key list: a list that fits in one page takes only the
    /// room it needs; else the whole room there is.
    fn keys_rows_per_column(&self, fit: Fit) -> usize {
        let all = self.key_rows();
        let columns = fit.columns.max(1);
        (all.len().div_ceil(columns).max(1)..=fit.rows)
            .find(|&r| paginate(&all, r, columns).len() == 1)
            .unwrap_or(fit.rows.max(1))
    }

    fn keys_page_model(&self, model: &mut Model, fit: Fit) {
        let w = &self.look.words;
        let all = self.key_rows();
        let columns = fit.columns.max(1);
        let rows_per_column = self.keys_rows_per_column(fit);
        let mut cut = paginate(&all, rows_per_column, columns);
        let pages = cut.len();
        let page = self.keys_page.min(pages - 1);
        model.rows = cut.swap_remove(page);
        model.columns = columns;
        model.rows_per_column = rows_per_column;
        model.notice = Some(match (&self.notice, self.capture) {
            (Some(text), _) => Notice {
                text: text.clone(),
                warn: true,
            },
            (None, Some(action)) => Notice {
                text: fill(
                    &w.keys_capture_notice,
                    &[("action", &self.action_label(action))],
                ),
                warn: true,
            },
            (None, None) => Notice {
                text: w.keys_hint.clone(),
                warn: false,
            },
        });
        let mut footer = Vec::new();
        if pages > 1 {
            footer.push(
                Control::new(&w.keys_prev, Item::KeysPage(page.saturating_sub(1)))
                    .disabled_if(page == 0),
            );
            footer.push(
                Control::new(
                    fill(
                        &w.keys_page,
                        &[
                            ("page", &(page + 1).to_string()),
                            ("pages", &pages.to_string()),
                        ],
                    ),
                    Item::Noop,
                )
                .disabled(),
            );
            footer.push(
                Control::new(&w.keys_next, Item::KeysPage(page + 1)).disabled_if(page + 1 >= pages),
            );
        }
        footer.push(Control::new(&w.keys_reset_all, Item::ResetAllKeys));
        footer.append(&mut model.footer);
        model.footer = footer;
    }
}

impl Control {
    fn disabled_if(mut self, yes: bool) -> Control {
        self.enabled = !yes;
        self
    }
}

impl Model {
    fn buttons(title: &str, buttons: Vec<Control>) -> Model {
        Model {
            kind: Kind::Buttons,
            title: title.to_owned(),
            buttons,
            tabs: Vec::new(),
            rows: Vec::new(),
            columns: 1,
            rows_per_column: 0,
            rows_reserved: 0,
            row_pad: false,
            label_px: None,
            width_px: None,
            notice: None,
            footer: Vec::new(),
            preview: None,
            preview_name: None,
            dots: None,
            progress: None,
        }
    }
}

/// The standard player colours (`units.ron`), for the swatches of the palette choice.
pub fn standard_swatches() -> Vec<[u8; 3]> {
    let style = sf_render::Style::embedded();
    (0..Palette::embedded().players.len() as u8)
        .map(|p| style.srgb(p))
        .collect()
}

#[cfg(test)]
mod tests;
