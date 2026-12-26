//! How the menus and the settings screen look and what they say (WP11.5a): every size, colour and word
//! in `assets/config/menu_look.ron`, compiled in like the other looks and checked when it is parsed.
//! Presentation only: nothing here reaches the simulation. The rules are in `docs/rules/menus.md`.

use std::fmt;
use std::sync::OnceLock;

use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use sf_engine::Action;
use sf_ui::BoxLook;

use crate::settings::{PaletteChoice, WindowMode};

/// The text of `assets/config/menu_look.ron`, compiled in.
pub const EMBEDDED_MENU_LOOK: &str = include_str!("../../../assets/config/menu_look.ron");

/// An sRGB colour, alpha last.
pub type Rgba = (u8, u8, u8, u8);

/// The panel in the middle of the window.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PanelLook {
    pub width_px: u16,
    /// The narrower panel of the start and pause menus.
    pub compact_width_px: u16,
    pub margin_px: u16,
    pub pad_px: u16,
    pub gap_px: u16,
    pub title_px: u16,
    pub title: Rgba,
    pub notice_height_px: u16,
    pub notice: Rgba,
    pub hint: Rgba,
}

/// The buttons of the start and pause menus.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ButtonLook {
    pub width_px: u16,
    pub height_px: u16,
}

/// The tabs of the settings.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TabLook {
    pub height_px: u16,
}

/// One line of the settings.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RowLook {
    pub height_px: u16,
    pub label_px: u16,
    pub gap_px: u16,
    pub heading: Rgba,
    /// The space between the edge of a row's band and its text, left and right, in a list (it shrinks where a
    /// column is narrow: at most a twentieth of its width).
    pub pad_px: u16,
}

/// The line of buttons under the settings.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FooterLook {
    pub height_px: u16,
    pub button_width_px: u16,
    /// A footer button with more words (the difficulty of the campaign).
    pub wide_button_width_px: u16,
}

/// The key list.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct KeysLook {
    pub columns: u8,
    pub column_min_px: u16,
    pub key_weight: u8,
    pub reset_weight: u8,
    pub fixed_key: String,
}

/// The ring round the current choice.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SelectedLook {
    pub ring_px: u16,
    pub ring: Rgba,
}

/// The swatch of a player colour.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SwatchLook {
    pub size_px: u16,
    pub outline: Rgba,
}

/// The buttons under the banner of a decided match.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ResultButtonsLook {
    pub gap_px: u16,
    pub below_banner_px: u16,
    pub width_px: u16,
    pub height_px: u16,
}

/// What the settings are before the player has chosen anything.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Defaults {
    pub window: WindowMode,
    pub frame_cap: Option<u32>,
    pub vsync: bool,
    pub ui_scale: f32,
    pub palette: PaletteChoice,
    /// Minutes of game time between autosaves, 0 = off (WP13.3a).
    pub autosave_minutes: u32,
}

/// Quick save, quick load and autosave (WP13.3a).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SavesLook {
    /// The folder of the saved games, beside the settings file.
    pub folder: String,
    /// The file of the quick save.
    pub quick_file: String,
    /// The files the autosaves rotate through.
    pub auto_files: Vec<String>,
    /// The file the last finished match is written to (WP13.2c): a replay only, never a quick-load candidate.
    pub last_file: String,
    /// How long the line about a save or load stays on the screen.
    pub notice_ms: u64,
    /// The most minutes an autosave interval of a hand-edited settings file may have.
    pub autosave_minutes_max: u32,
    /// What each known file in the folder is called on the load list (WP13.3b-1). A file that is not here shows
    /// under its own name.
    pub names: Vec<SaveName>,
    /// How the columns of a row of the load list share the width.
    pub list: ListLook,
}

/// What kind of file a save file is: what `row_actions` decides the buttons of its row by.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum FileKind {
    /// The quick-save file.
    Quick,
    /// One of the autosave slots.
    Auto,
    /// The file of the last match (WP13.2c): it is watched, never loaded.
    LastMatch,
    /// Any other `*.sfsg` in the folder; never named in the RON file.
    Other,
}

/// The name of one known save file on the load list.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SaveName {
    pub file: String,
    pub kind: FileKind,
    /// What the player reads.
    pub label: String,
}

/// The widths of the parts of a load-list row: the label (the kind of save) in pixels, the rest as weights.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ListLook {
    /// The width of the panel of the list, logical pixels (clamped to the window like the other panels).
    pub width_px: u16,
    /// The width of the label column (the settings rows use `row.label_px`; a kind of save is a short word).
    pub label_px: u16,
    /// The match, the level and the game time.
    pub info_weight: u8,
    /// The date and time the file was written.
    pub when_weight: u8,
    /// Load, or the status that takes its place ("match file not found"), or the question "Delete?".
    pub action_weight: u8,
    /// Watch from start (WP13.2c).
    pub watch_weight: u8,
    /// Delete, or "Yes" while it asks.
    pub delete_weight: u8,
}

/// The replay's viewer (WP13.2b): the two jumps, the names of the speeds, the words of the line in the notice strip and
/// of the verdict, and the colours of the verdict.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ReplayLook {
    /// How far the short and the long jump key go, in minutes of game time.
    pub jump_minutes: (u32, u32),
    /// What each speed is called, slowest first, the last being Max ([`crate::sim_thread::Speed::ALL`]).
    pub speed_labels: Vec<String>,
    /// The text size of the verdict, logical pixels.
    pub verdict_px: u16,
    /// The fastest speed at which the announcer still speaks (above it no line is raised).
    pub announcer_max_speed: crate::sim_thread::Speed,
    pub verdict_proven: Rgba,
    pub verdict_diverged: Rgba,
    pub verdict_unverified: Rgba,
    /// The line while the replay runs. `{speed}` is a name of `speed_labels`, `{measured}` the speed the sim really
    /// reaches (ticks seen per second over the 20 of 1x, `{measured}x`), `{at}` and `{total}` minutes and seconds
    /// of game time, `{view}` whose view it is.
    pub line: String,
    /// The line while the viewer holds the replay (no speed to measure); it steps tick by tick, so this one
    /// has the `{tick}` too.
    pub line_held: String,
    /// The line while a jump runs.
    pub line_jumping: String,
    /// The line once the replay has ended and has its verdict.
    pub line_ended: String,
    /// `{n}` is the player number.
    pub view_player: String,
    pub view_all: String,
    pub proven: String,
    pub diverged: String,
    pub unverified: String,
}

/// One row of the key list.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct KeyRow {
    pub action: Action,
    pub label: String,
}

/// A group of rows under a heading.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct KeyGroup {
    pub title: String,
    pub rows: Vec<KeyRow>,
}

/// Defines [`Words`] and its `Deserialize`, which reads the texts into one list in a loop. The derived one has a
/// local variable per field in one function; with the 100 fields of `Words` the compiler spent about 80 seconds on
/// that function, again after nearly every edit of the crate (WP0.117). What is accepted and refused is the same.
/// Every field after `ai_level_names` must be a `String`; for another type, give it a place of its own as the names have.
macro_rules! words {
    (
        $(#[$meta:meta])*
        pub struct Words {
            $(#[$names_meta:meta])*
            pub ai_level_names: Vec<(String, String)>,
            $($(#[$text_meta:meta])* pub $text:ident: String,)*
        }
    ) => {
        $(#[$meta])*
        pub struct Words {
            $(#[$names_meta])*
            pub ai_level_names: Vec<(String, String)>,
            $($(#[$text_meta])* pub $text: String,)*
        }

        impl Words {
            /// The fields of the file: the level names, then every text in the order of the struct.
            const FIELDS: &'static [&'static str] = &["ai_level_names", $(stringify!($text)),*];

            /// `texts` holds one text per field after the first of [`Words::FIELDS`], in that order.
            fn from_parts(ai_level_names: Vec<(String, String)>, texts: Vec<String>) -> Words {
                let mut texts = texts.into_iter();
                Words {
                    ai_level_names,
                    $($text: texts.next().expect("a text for every field"),)*
                }
            }
        }
    };
}

words! {
    /// Every word the menus say. `{name}` marks a place that is filled in.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Words {
        /// The word of each level of `ai_levels.ron`: `(profile name, what the player reads)`.
        pub ai_level_names: Vec<(String, String)>,
        pub game_title: String,
        pub paused_title: String,
        pub settings_title: String,
        pub start_match: String,
        /// The start menu's match against the computer opponent (WP9.4c).
        pub start_ai_match: String,
        /// The button that chooses its level; `{level}` is the word of the level (`ai_level_names`).
        pub ai_level: String,
        pub start_sandbox: String,
        pub settings: String,
        pub quit: String,
        pub resume: String,
        pub quick_save: String,
        /// The button of the start and pause menus that opens the load list (WP13.3b-1), and the list's title.
        pub load_game: String,
        pub saves_title: String,
        pub saves_empty: String,
        /// More rows than the window holds: `{count}` is how many are left out.
        pub saves_more: String,
        /// A row's match: `{match}`, `{level}` (the word of the AI level, or `saves_no_ai`) and `{time}` (game time).
        pub saves_info: String,
        pub saves_no_ai: String,
        /// A row whose header could not be read: nothing is known of its match.
        pub saves_no_info: String,
        /// When the file was written: `{date}` and `{time}`.
        pub saves_when: String,
        pub saves_load: String,
        pub saves_delete: String,
        pub saves_delete_ask: String,
        pub saves_delete_yes: String,
        pub saves_status_older: String,
        pub saves_status_newer: String,
        pub saves_status_damaged: String,
        pub saves_status_missing: String,
        /// `{name}` is the file.
        pub saves_deleted: String,
        /// `{name}` is the file, `{why}` the reason.
        pub saves_delete_failed: String,
        /// Delete of a file that is still being written.
        pub saves_delete_busy: String,
        pub save_done: String,
        pub save_auto: String,
        /// `{why}` is the reason.
        pub save_failed: String,
        pub load_done: String,
        /// `{why}` is the reason.
        pub load_failed: String,
        pub save_none: String,
        pub save_not_match: String,
        pub save_replay: String,
        pub save_no_folder: String,
        pub save_menu_open: String,
        /// A quick load while a save asked for is not written yet.
        pub save_busy: String,
        /// A save after the match has a result.
        pub save_over: String,
        /// The start menu's entry that plays the last finished match again (WP13.2c); greyed out without the file.
        pub watch_last: String,
        /// The load list's button that plays a save from the start of its match.
        pub saves_watch: String,
        /// What the row of the last match shows where Load would be: it can only be watched.
        pub saves_replay_only: String,
        /// The refusal of a load of the last match's file.
        pub load_replay_only: String,
        /// A replay the menu asked for was refused; `{why}` is the reason.
        pub watch_failed: String,
        pub restart: String,
        pub main_menu: String,
        pub back: String,
        pub tab_keys: String,
        pub tab_graphics: String,
        pub tab_accessibility: String,
        pub tab_sound: String,
        pub keys_hint: String,
        pub keys_capture: String,
        pub keys_capture_notice: String,
        pub keys_conflict: String,
        pub keys_menu_row: String,
        pub keys_reset: String,
        pub keys_reset_all: String,
        pub keys_page: String,
        pub keys_prev: String,
        pub keys_next: String,
        pub window: String,
        pub windowed: String,
        pub borderless: String,
        pub frame_cap: String,
        pub frame_cap_off: String,
        pub frame_cap_hz: String,
        pub vsync: String,
        pub on: String,
        pub off: String,
        pub ui_scale: String,
        pub ui_scale_percent: String,
        pub player_colours: String,
        pub palette_standard: String,
        pub palette_colour_blind: String,
        pub hud_position: String,
        pub hud_centred: String,
        pub hud_edges: String,
        pub reduce_motion: String,
        pub sound_volumes: String,
        pub sound_master: String,
        pub sound_music: String,
        pub sound_effects: String,
        pub sound_voices: String,
        pub sound_less: String,
        pub sound_more: String,
        pub sound_percent: String,
        pub sound_test: String,
        pub sound_ra_heading: String,
        pub sound_ra_switch: String,
        pub sound_ra_folder: String,
        pub sound_ra_folder_none: String,
        pub sound_ra_hint: String,
        pub sound_ra_no_folder: String,
        pub sound_ra_not_found: String,
        pub sound_ra_loading: String,
        pub sound_ra_found: String,
    }
}

impl<'de> Deserialize<'de> for Words {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Words, D::Error> {
        deserializer.deserialize_struct("Words", Words::FIELDS, WordsVisitor)
    }
}

struct WordsVisitor;

impl<'de> Visitor<'de> for WordsVisitor {
    type Value = Words;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("struct Words")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Words, A::Error> {
        let mut names = None;
        let mut texts: Vec<Option<String>> = vec![None; Words::FIELDS.len() - 1];
        while let Some(WordsField(i)) = map.next_key()? {
            let seen = match i.checked_sub(1) {
                None => names.is_some(),
                Some(t) => texts[t].is_some(),
            };
            if seen {
                return Err(de::Error::duplicate_field(Words::FIELDS[i]));
            }
            match i.checked_sub(1) {
                None => names = Some(map.next_value()?),
                Some(t) => texts[t] = Some(map.next_value()?),
            }
        }
        let names = names.ok_or_else(|| de::Error::missing_field(Words::FIELDS[0]))?;
        let texts = texts
            .into_iter()
            .zip(&Words::FIELDS[1..])
            .map(|(text, field)| text.ok_or_else(|| de::Error::missing_field(field)))
            .collect::<Result<Vec<String>, _>>()?;
        Ok(Words::from_parts(names, texts))
    }
}

/// The place of a field name in [`Words::FIELDS`].
struct WordsField(usize);

impl<'de> Deserialize<'de> for WordsField {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<WordsField, D::Error> {
        struct NameVisitor;
        impl Visitor<'_> for NameVisitor {
            type Value = WordsField;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("field identifier")
            }

            fn visit_str<E: de::Error>(self, name: &str) -> Result<WordsField, E> {
                Words::FIELDS
                    .iter()
                    .position(|f| *f == name)
                    .map(WordsField)
                    .ok_or_else(|| de::Error::unknown_field(name, Words::FIELDS))
            }
        }
        deserializer.deserialize_identifier(NameVisitor)
    }
}

impl Words {
    /// What the player reads for the AI level `level` (its name when it has no word, which `check` rules out).
    pub fn ai_level_name<'a>(&'a self, level: &'a str) -> &'a str {
        self.ai_level_names
            .iter()
            .find(|(n, _)| n == level)
            .map_or(level, |(_, w)| w.as_str())
    }
}

/// The picture of the chosen map on the setup screen (WP15.1b-2).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MapPreviewLook {
    /// The picture's own largest side at UI scale 1, in pixels.
    pub side_px: u16,
    /// The setup screen shows the picture only with this many rows of room (`menu_view::fit`) and room for two columns.
    pub min_rows: u16,
    /// The frame round the picture and the colour behind a map that is not square.
    pub frame: Rgba,
    pub backdrop: Rgba,
    /// The square on a start place, in pixels at UI scale 1, and the line round it. Its colour is the one of the
    /// player's dots on the radar ([`crate::hud::dot_color`]), so it is not here.
    pub mark_px: u16,
    pub mark_outline: Rgba,
    /// The word beside the player's own start, and the room round it on its plate.
    pub you: String,
    pub you_pad_px: u16,
}

/// The setup screen of "Match against the computer" (WP15.1b-2): its words and sizes.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SkirmishLook {
    pub title: String,
    /// The label of the line with the computer level button.
    pub level_label: String,
    pub start: String,
    pub choose: String,
    /// The button of the map that is chosen.
    pub chosen: String,
    pub empty: String,
    pub prev: String,
    pub next: String,
    /// `{page}` and `{pages}`.
    pub page: String,
    /// What a row says of its map: `{size}` and `{players}`.
    pub info: String,
    /// `{w}` and `{h}` cells.
    pub size: String,
    /// What a row says of a map that cannot be played. No reason, no path: the reason goes to the log.
    pub broken: String,
    /// What the notice line says when the list is empty or the chosen map cannot be played.
    pub none_playable: String,
    pub label_px: u16,
    pub info_weight: u8,
    pub choose_weight: u8,
    pub preview: MapPreviewLook,
}

/// The campaign screen, the screen after a mission and the progress file (WP12.8-6).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CampaignLook {
    /// The name of the progress file, beside the settings file.
    pub file: String,
    /// The button of the start menu.
    pub open: String,
    /// `{campaign}`.
    pub title: String,
    /// The name of a row: `{n}` and `{title}`.
    pub mission: String,
    pub done: String,
    pub available: String,
    pub locked: String,
    pub not_built: String,
    /// A mission whose file cannot be played. No reason, no path: the reason goes to the log.
    pub broken: String,
    pub choose: String,
    pub chosen: String,
    pub start: String,
    /// The button that chooses the difficulty (WP12.8-9); `{level}` is a word of `difficulty_names`.
    pub difficulty: String,
    /// Easy, Normal, Hard.
    pub difficulty_names: (String, String, String),
    pub prev: String,
    pub next: String,
    /// `{page}` and `{pages}`.
    pub page: String,
    /// The notice line when nothing can be started.
    pub none_playable: String,
    /// The notice line when a mission did not start after all.
    pub cannot_start: String,
    pub progress_broken: String,
    pub progress_newer: String,
    pub progress_unreadable: String,
    pub progress_unsaved: String,
    pub label_px: u16,
    pub place_weight: u8,
    pub state_weight: u8,
    pub choose_weight: u8,
    pub result: MissionResultLook,
}

impl CampaignLook {
    /// What the player reads for `level`.
    pub fn difficulty_name(&self, level: sf_bridge::Difficulty) -> &str {
        let (easy, normal, hard) = &self.difficulty_names;
        match level {
            sf_bridge::Difficulty::Easy => easy,
            sf_bridge::Difficulty::Normal => normal,
            sf_bridge::Difficulty::Hard => hard,
        }
    }
}

/// The screen after a mission (WP12.8-6).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MissionResultLook {
    pub won: String,
    pub lost: String,
    /// What the screen says when the mission has no closing message of its own.
    pub won_line: String,
    pub lost_line: String,
    pub time: String,
    pub own_losses: String,
    pub enemy_losses: String,
    /// The three facts on one line, for a low window: `{time}`, `{own}` and `{enemy}`.
    pub short: String,
    pub forward: String,
    pub again: String,
    pub missions: String,
    pub width_px: u16,
    pub label_px: u16,
    /// Ticks between the end of the mission and the screen.
    pub delay_ticks: u32,
    /// The last message counts as the closing one when it is at most this many ticks older than the end.
    pub closing_ticks: u32,
}

/// The bar of the loading screen: one part for each step of the start.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LoadingBar {
    pub height_px: u16,
    /// The width of the mark on the part that is being made.
    pub mark_px: u16,
    /// How long the mark takes over that part and back.
    pub mark_ms: u16,
    /// Under the whole bar.
    pub bed: BoxLook,
    /// The parts that are not done, and those that are.
    pub rest: BoxLook,
    pub done: BoxLook,
    pub mark: BoxLook,
}

impl LoadingBar {
    fn check(&self) -> Result<(), String> {
        if self.height_px == 0 || self.mark_px == 0 {
            return Err("loading.bar.height_px and mark_px must be above 0".into());
        }
        // Slower than once in a second, as every light of the HUD that comes and goes.
        if self.mark_ms < 1000 {
            return Err("loading.bar.mark_ms must be at least 1000".into());
        }
        for (name, look) in [
            ("bed", &self.bed),
            ("rest", &self.rest),
            ("done", &self.done),
            ("mark", &self.mark),
        ] {
            look.check(&format!("loading.bar.{name}"))?;
        }
        Ok(())
    }

    /// How far over its part the mark is at `ms` of the frames' clock, permille: there and back, slower at the ends. In
    /// the middle without a clock ("Reduce motion").
    pub fn mark_at(&self, ms: Option<u64>) -> u16 {
        let Some(ms) = ms else { return 500 };
        let turn = u64::from(self.mark_ms);
        let t = (ms % turn) as f64 / turn as f64;
        ((1.0 - (t * std::f64::consts::TAU).cos()) * 500.0).round() as u16
    }
}

/// The window while the ground cannot be drawn yet (WP11.11v).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LoadingLook {
    /// The colour under the menu, before the dim.
    pub fill: (u8, u8, u8),
    /// The screen of a game that waits for the ground.
    pub title: String,
    pub line: String,
    /// What the menus say when it will never come. No reason: that is for the log.
    pub failed: String,
    pub bar: LoadingBar,
}

/// The whole of `menu_look.ron`, checked.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MenuLook {
    pub dim: Rgba,
    pub loading: LoadingLook,
    pub panel: PanelLook,
    pub button: ButtonLook,
    pub tab: TabLook,
    pub row: RowLook,
    pub footer: FooterLook,
    pub keys: KeysLook,
    pub selected: SelectedLook,
    pub swatch: SwatchLook,
    pub result_buttons: ResultButtonsLook,
    pub ui_scales: Vec<f32>,
    pub frame_caps: Vec<Option<u32>>,
    pub defaults: Defaults,
    pub saves: SavesLook,
    pub skirmish: SkirmishLook,
    pub campaign: CampaignLook,
    pub replay: ReplayLook,
    pub key_groups: Vec<KeyGroup>,
    pub words: Words,
}

impl MenuLook {
    /// Parses and checks `text`: sizes above zero, a panel that holds the title, UI scales that rise
    /// inside the range the UI allows, frame caps that rise, defaults that are among the choices, and
    /// key rows that name an action once and are not the menu key.
    pub fn from_ron(text: &str) -> Result<MenuLook, String> {
        let look: MenuLook = ron::from_str(text).map_err(|e| e.to_string())?;
        look.check()?;
        Ok(look)
    }

    fn check(&self) -> Result<(), String> {
        let l = &self.loading;
        if [&l.title, &l.line, &l.failed].iter().any(|w| w.is_empty()) {
            return Err("loading has an empty word".into());
        }
        l.bar.check()?;
        let p = &self.panel;
        if p.width_px == 0 || p.compact_width_px == 0 || p.title_px == 0 || p.notice_height_px == 0
        {
            return Err(
                "panel.width_px, compact_width_px, title_px and notice_height_px must be above 0"
                    .into(),
            );
        }
        if self.button.width_px == 0 || self.button.height_px == 0 {
            return Err("button.width_px and height_px must be above 0".into());
        }
        if self.tab.height_px == 0 || self.row.height_px == 0 || self.footer.height_px == 0 {
            return Err("tab, row and footer heights must be above 0".into());
        }
        if self.row.label_px == 0
            || self.footer.button_width_px == 0
            || self.footer.wide_button_width_px == 0
        {
            return Err("row.label_px and footer.button_width_px must be above 0".into());
        }
        if self.keys.columns == 0
            || self.keys.columns > 4
            || self.keys.key_weight == 0
            || self.keys.reset_weight == 0
        {
            return Err("keys.columns must be 1 to 4 and the weights above 0".into());
        }
        if self.result_buttons.width_px == 0 || self.result_buttons.height_px == 0 {
            return Err("result_buttons.width_px and height_px must be above 0".into());
        }
        if self.swatch.size_px == 0 {
            return Err("swatch.size_px must be above 0".into());
        }
        let scales = &self.ui_scales;
        if scales.is_empty() || scales.len() > 8 {
            return Err("ui_scales needs 1 to 8 choices".into());
        }
        let range = sf_ui::color::MIN_SCALE..=sf_ui::color::MAX_SCALE;
        if scales.iter().any(|s| !s.is_finite() || !range.contains(s))
            || scales.windows(2).any(|w| w[0] >= w[1])
        {
            return Err(format!(
                "ui_scales must rise and lie between {} and {}",
                sf_ui::color::MIN_SCALE,
                sf_ui::color::MAX_SCALE
            ));
        }
        if !scales.contains(&self.defaults.ui_scale) {
            return Err("defaults.ui_scale must be one of ui_scales".into());
        }
        let caps = &self.frame_caps;
        if caps.is_empty() || caps.len() > 8 {
            return Err("frame_caps needs 1 to 8 choices".into());
        }
        let hz: Vec<u32> = caps.iter().flatten().copied().collect();
        if hz.contains(&0) || hz.windows(2).any(|w| w[0] >= w[1]) {
            return Err("frame_caps must be above 0 and rise".into());
        }
        if !caps.contains(&self.defaults.frame_cap) {
            return Err("defaults.frame_cap must be one of frame_caps".into());
        }
        // Every shipped AI level has its word, and no word is for a level that is not shipped (WP9.4c).
        let levels = &crate::ai_level::AiLevels::embedded().levels;
        let named: Vec<&String> = self.words.ai_level_names.iter().map(|(n, _)| n).collect();
        if named.len() != levels.len() || !levels.iter().all(|l| named.contains(&l)) {
            return Err(format!(
                "words.ai_level_names must name exactly the levels of ai_levels.ron ({})",
                levels.join(", ")
            ));
        }
        if self.words.ai_level_names.iter().any(|(_, w)| w.is_empty()) {
            return Err("words.ai_level_names has an empty word".into());
        }
        if !self.words.ai_level.contains("{level}") {
            return Err("words.ai_level must have a {level} place".into());
        }
        let sv = &self.saves;
        let plain = |name: &str| {
            !name.is_empty() && !name.contains(['/', '\\']) && name != "." && name != ".."
        };
        if !plain(&sv.folder)
            || !plain(&sv.quick_file)
            || !plain(&sv.last_file)
            || !sv.auto_files.iter().all(|f| plain(f))
        {
            return Err(
                "saves.folder, quick_file, last_file and auto_files must be plain file names"
                    .into(),
            );
        }
        if sv.auto_files.is_empty() || sv.auto_files.len() > 9 {
            return Err("saves.auto_files needs 1 to 9 files".into());
        }
        let mut names: Vec<&String> = sv.auto_files.iter().collect();
        names.push(&sv.quick_file);
        names.push(&sv.last_file);
        names.sort();
        if names.windows(2).any(|w| w[0] == w[1]) {
            return Err("saves.quick_file, last_file and auto_files must all differ".into());
        }
        if sv.notice_ms == 0 {
            return Err("saves.notice_ms must be above 0".into());
        }
        if sv.autosave_minutes_max == 0 || self.defaults.autosave_minutes > sv.autosave_minutes_max
        {
            return Err(
                "saves.autosave_minutes_max must be above 0 and defaults.autosave_minutes within it"
                    .into(),
            );
        }
        self.check_save_list()?;
        self.check_skirmish()?;
        self.check_campaign()?;
        for place in [
            &self.words.save_failed,
            &self.words.load_failed,
            &self.words.watch_failed,
        ] {
            if !place.contains("{why}") {
                return Err(
                    "words.save_failed, load_failed and watch_failed must have a {why} place"
                        .into(),
                );
            }
        }
        let r = &self.replay;
        if r.jump_minutes.0 == 0 || r.jump_minutes.0 >= r.jump_minutes.1 {
            return Err(
                "replay.jump_minutes must be above 0 and the long jump longer than the short"
                    .into(),
            );
        }
        if r.speed_labels.len() != crate::sim_thread::Speed::ALL.len()
            || r.speed_labels.iter().any(String::is_empty)
        {
            return Err(format!(
                "replay.speed_labels needs one name for each of the {} speeds",
                crate::sim_thread::Speed::ALL.len()
            ));
        }
        if r.verdict_px == 0 {
            return Err("replay.verdict_px must be above 0".into());
        }
        for (name, line, places) in [
            (
                "line",
                &r.line,
                &["{speed}", "{measured}", "{at}", "{total}", "{view}"][..],
            ),
            (
                "line_held",
                &r.line_held,
                &["{at}", "{total}", "{tick}", "{view}"][..],
            ),
            (
                "line_jumping",
                &r.line_jumping,
                &["{at}", "{total}", "{view}"][..],
            ),
            (
                "line_ended",
                &r.line_ended,
                &["{at}", "{total}", "{view}"][..],
            ),
            ("view_player", &r.view_player, &["{n}"][..]),
        ] {
            if let Some(missing) = places.iter().find(|p| !line.contains(**p)) {
                return Err(format!("replay.{name} must have a {missing} place"));
            }
        }
        if [&r.view_all, &r.proven, &r.diverged, &r.unverified]
            .iter()
            .any(|w| w.is_empty())
        {
            return Err(
                "replay.view_all, proven, diverged and unverified must not be empty".into(),
            );
        }
        let mut seen: Vec<Action> = Vec::new();
        for row in self.key_groups.iter().flat_map(|g| &g.rows) {
            if row.action == Action::Quit {
                return Err("Quit is the menu key and cannot be a row of the key list".into());
            }
            if seen.contains(&row.action) {
                return Err(format!("{:?} is in the key list twice", row.action));
            }
            if row.label.is_empty() {
                return Err(format!("{:?} has no label", row.action));
            }
            seen.push(row.action);
        }
        if seen.is_empty() {
            return Err("the key list is empty".into());
        }
        Ok(())
    }

    /// The campaign (WP12.8-6): sizes above zero, a plain file name that is not a saved game's, every word with the
    /// places the code fills in.
    fn check_campaign(&self) -> Result<(), String> {
        let k = &self.campaign;
        let e = &k.result;
        let plain = k.file.strip_suffix(".ron").is_some_and(|stem| {
            !stem.is_empty()
                && stem
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        });
        if !plain || k.file == crate::settings::FILE_NAME {
            return Err("campaign.file must be a plain name.ron, not the settings file".into());
        }
        if k.label_px == 0 || k.place_weight == 0 || k.state_weight == 0 || k.choose_weight == 0 {
            return Err("campaign.label_px and the weights must be above 0".into());
        }
        let (easy, normal, hard) = &k.difficulty_names;
        if !k.difficulty.contains("{level}") || [easy, normal, hard].iter().any(|w| w.is_empty()) {
            return Err("campaign.difficulty needs a {level} place and three names".into());
        }
        if e.width_px == 0 || e.label_px == 0 {
            return Err("campaign.result: width_px and label_px must be above 0".into());
        }
        let texts = [
            &k.open,
            &k.done,
            &k.available,
            &k.locked,
            &k.not_built,
            &k.broken,
            &k.choose,
            &k.chosen,
            &k.start,
            &k.prev,
            &k.next,
            &k.none_playable,
            &k.cannot_start,
            &k.progress_broken,
            &k.progress_newer,
            &k.progress_unreadable,
            &k.progress_unsaved,
            &e.won,
            &e.lost,
            &e.won_line,
            &e.lost_line,
            &e.time,
            &e.own_losses,
            &e.enemy_losses,
            &e.forward,
            &e.again,
            &e.missions,
        ];
        if texts.iter().any(|t| t.is_empty()) {
            return Err("campaign: a word is empty".into());
        }
        let places: [(&str, &str, &[&str]); 4] = [
            ("title", &k.title, &["{campaign}"]),
            ("mission", &k.mission, &["{n}", "{title}"]),
            ("page", &k.page, &["{page}", "{pages}"]),
            ("result.short", &e.short, &["{time}", "{own}", "{enemy}"]),
        ];
        for (name, text, need) in places {
            if let Some(missing) = need.iter().find(|n| !text.contains(**n)) {
                return Err(format!("campaign.{name} must have a {missing} place"));
            }
        }
        Ok(())
    }

    /// The setup screen (WP15.1b-2): sizes above zero, a picture that has room for something, every word with the
    /// places the code fills in.
    fn check_skirmish(&self) -> Result<(), String> {
        let k = &self.skirmish;
        let v = &k.preview;
        if k.label_px == 0 || k.info_weight == 0 || k.choose_weight == 0 {
            return Err("skirmish.label_px and the weights must be above 0".into());
        }
        if v.side_px == 0 || v.min_rows == 0 || !(5..=40).contains(&v.mark_px) {
            return Err(
                "skirmish.preview: side_px and min_rows must be above 0, mark_px 5 to 40".into(),
            );
        }
        // The picture must fit the rows the screen insists on for showing it, or the panel would outgrow the window.
        let pitch = u32::from(self.row.height_px) + u32::from(self.row.gap_px);
        if u32::from(v.min_rows) * pitch < u32::from(v.side_px) {
            return Err("skirmish.preview: min_rows rows must be at least side_px high".into());
        }
        let texts = [
            &k.title,
            &k.level_label,
            &k.start,
            &k.choose,
            &k.empty,
            &k.prev,
            &k.next,
            &k.none_playable,
            &k.chosen,
            &k.broken,
            &v.you,
        ];
        if texts.iter().any(|t| t.is_empty()) {
            return Err("skirmish: a word is empty".into());
        }
        let places: [(&str, &str, &[&str]); 3] = [
            ("page", &k.page, &["{page}", "{pages}"]),
            ("info", &k.info, &["{size}", "{players}"]),
            ("size", &k.size, &["{w}", "{h}"]),
        ];
        for (name, text, need) in places {
            if let Some(missing) = need.iter().find(|n| !text.contains(**n)) {
                return Err(format!("skirmish.{name} must have a {missing} place"));
            }
        }
        Ok(())
    }

    /// The load list (WP13.3b-1): every file the game itself writes has its name, once; the weights are above 0;
    /// the words have the places the code fills in.
    fn check_save_list(&self) -> Result<(), String> {
        let sv = &self.saves;
        let l = &sv.list;
        if l.label_px == 0
            || l.width_px == 0
            || l.info_weight == 0
            || l.when_weight == 0
            || l.action_weight == 0
            || l.watch_weight == 0
            || l.delete_weight == 0
        {
            return Err("saves.list label_px and weights must be above 0".into());
        }
        let known = |file: &str, kind: FileKind| {
            sv.names
                .iter()
                .any(|n| n.file == file && n.kind == kind && !n.label.is_empty())
        };
        if !known(&sv.quick_file, FileKind::Quick)
            || !sv.auto_files.iter().all(|f| known(f, FileKind::Auto))
            || !known(&sv.last_file, FileKind::LastMatch)
        {
            return Err(
                "saves.names must name quick_file (Quick), every auto file (Auto) and last_file (LastMatch)"
                    .into(),
            );
        }
        let mut files: Vec<&String> = sv.names.iter().map(|n| &n.file).collect();
        files.sort();
        if files.windows(2).any(|w| w[0] == w[1]) {
            return Err("saves.names names a file twice".into());
        }
        if sv.names.iter().any(|n| {
            n.kind == FileKind::Other || n.label.is_empty() || n.file.contains(['/', '\\'])
        }) {
            return Err(
                "saves.names has an entry that is Other, unlabelled or not a plain file name"
                    .into(),
            );
        }
        let w = &self.words;
        let places: [(&str, &[&str]); 6] = [
            (&w.saves_more, &["{count}"]),
            (&w.saves_info, &["{match}", "{level}", "{time}"]),
            (&w.saves_when, &["{date}", "{time}"]),
            (&w.saves_deleted, &["{name}"]),
            (&w.saves_delete_failed, &["{name}", "{why}"]),
            (&w.saves_delete_busy, &["{name}"]),
        ];
        // The times are UTC (the standard library knows no local time zone): the word must stay beside them.
        if !w.saves_when.contains("UTC") {
            return Err(format!("words.saves_when must say UTC: {}", w.saves_when));
        }
        for (text, need) in places {
            if need.iter().any(|n| !text.contains(n)) {
                return Err(format!(
                    "a words.saves_* text lacks one of {need:?}: {text}"
                ));
            }
        }
        Ok(())
    }

    /// The kind and the name of the save file `file` on the load list: the table's, else the file name itself.
    pub fn save_name(&self, file: &str) -> (FileKind, String) {
        self.saves
            .names
            .iter()
            .find(|n| n.file == file)
            .map_or_else(
                || (FileKind::Other, file.to_owned()),
                |n| (n.kind, n.label.clone()),
            )
    }

    /// The colour of the window under the menu while there is no scene.
    pub fn fill(&self) -> [u8; 3] {
        let (r, g, b) = self.loading.fill;
        [r, g, b]
    }

    /// [`MenuLook::fill`] as it looks through the dim of an open menu: what the window shows before there is a menu to draw,
    /// so that nothing changes when the menu comes.
    pub fn dimmed_fill(&self) -> [u8; 3] {
        use sf_ui::theme::{linear_to_srgb, srgb_to_linear};
        let (r, g, b, a) = self.dim;
        let share = f32::from(a) / 255.0;
        let [fr, fg, fb] = self.fill();
        [(fr, r), (fg, g), (fb, b)].map(|(under, over)| {
            linear_to_srgb(srgb_to_linear(under) * (1.0 - share) + srgb_to_linear(over) * share)
        })
    }

    /// The look compiled into the binary.
    pub fn embedded() -> &'static MenuLook {
        static LOOK: OnceLock<MenuLook> = OnceLock::new();
        LOOK.get_or_init(|| {
            MenuLook::from_ron(EMBEDDED_MENU_LOOK).expect("the shipped menu_look.ron is valid")
        })
    }
}

/// `text` with each `{name}` replaced by its value (`pairs` are `(name, value)`).
pub fn fill(text: &str, pairs: &[(&str, &str)]) -> String {
    let mut out = text.to_owned();
    for (name, value) in pairs {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WP11.17a fix round: the menus draw their text and frame colours from `menu_look.ron`, the
    /// contrast check reads them from `ui_theme.ron`. Until 11.17i makes the menus refer to theme
    /// colours by name, this ties the two so a colour the check never saw cannot be drawn.
    #[test]
    fn the_menu_colours_are_the_theme_s() {
        let l = MenuLook::embedded();
        let t = sf_ui::Theme::embedded();
        let rgba = |c: sf_ui::Color| (c.0, c.1, c.2, c.3);
        assert_eq!(
            l.panel.title,
            rgba(t.text.label),
            "panel.title = text.label"
        );
        assert_eq!(
            l.panel.notice,
            rgba(t.text.warning),
            "panel.notice = text.warning"
        );
        assert_eq!(l.panel.hint, rgba(t.text.hint), "panel.hint = text.hint");
        assert_eq!(
            l.row.heading,
            rgba(t.text.heading),
            "row.heading = text.heading"
        );
        assert_eq!(
            l.selected.ring,
            rgba(t.accents.ochre),
            "selected.ring = accents.ochre"
        );
    }

    #[test]
    fn the_shipped_look_is_pinned() {
        let l = MenuLook::embedded();
        assert_eq!(l.dim, (0, 0, 0, 170));
        let p = &l.panel;
        assert_eq!(
            (p.width_px, p.margin_px, p.pad_px, p.gap_px),
            (760, 12, 18, 8)
        );
        assert_eq!(p.compact_width_px, 360);
        assert_eq!((p.title_px, p.notice_height_px), (28, 22));
        assert_eq!(
            (p.title, p.notice, p.hint),
            (
                (228, 233, 236, 255),
                (236, 180, 84, 255),
                (176, 184, 190, 255)
            )
        );
        assert_eq!((l.button.width_px, l.button.height_px), (300, 38));
        assert_eq!(l.tab.height_px, 30);
        assert_eq!(
            (l.row.height_px, l.row.label_px, l.row.gap_px),
            (28, 170, 6)
        );
        assert_eq!(l.row.pad_px, 12);
        assert_eq!((l.footer.height_px, l.footer.button_width_px), (32, 120));
        assert_eq!(l.footer.wide_button_width_px, 180);
        let k = &l.keys;
        assert_eq!(
            (k.columns, k.column_min_px, k.key_weight, k.reset_weight),
            (2, 300, 3, 2)
        );
        assert_eq!(k.fixed_key, "Esc");
        assert_eq!(
            (l.selected.ring_px, l.selected.ring),
            (2, (222, 172, 92, 255))
        );
        assert_eq!(l.swatch.size_px, 14);
        let r = &l.result_buttons;
        assert_eq!(
            (r.gap_px, r.below_banner_px, r.width_px, r.height_px),
            (8, 8, 150, 32)
        );
        assert_eq!(l.ui_scales, [0.75, 1.0, 1.25, 1.5, 2.0]);
        assert_eq!(
            l.frame_caps,
            [None, Some(30), Some(60), Some(120), Some(144)]
        );
        let d = &l.defaults;
        assert_eq!(
            (d.window, d.frame_cap, d.vsync, d.ui_scale, d.palette),
            (
                WindowMode::Windowed,
                None,
                true,
                1.0,
                PaletteChoice::Standard
            )
        );
        let titles: Vec<_> = l.key_groups.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Camera",
                "Orders",
                "Building and production",
                "Selection",
                "Saving",
                "Replay",
                "Window and tools"
            ]
        );
        let rows: usize = l.key_groups.iter().map(|g| g.rows.len()).sum();
        assert_eq!(rows, 43);
        // The replay's viewer (WP13.2b): the jumps, the names of the speeds in the order of `Speed::ALL`, the
        // verdict and its words.
        let r = &l.replay;
        assert_eq!(r.jump_minutes, (1, 5));
        assert_eq!(r.speed_labels, ["0.5x", "1x", "2x", "4x", "8x", "max"]);
        assert_eq!(r.verdict_px, 22);
        assert_eq!(r.announcer_max_speed, crate::sim_thread::Speed::Two);
        assert_eq!(r.verdict_proven, (140, 220, 150, 255));
        assert_eq!(r.verdict_diverged, (255, 110, 100, 255));
        assert_eq!(r.verdict_unverified, (255, 200, 110, 255));
        assert_eq!(
            r.line,
            "REPLAY {speed} ({measured}) · {at} / {total} · {view}"
        );
        assert_eq!(
            r.line_held,
            "REPLAY paused · {at} / {total} · tick {tick} · {view}"
        );
        assert_eq!(r.line_jumping, "REPLAY jumping · {at} / {total} · {view}");
        assert_eq!(r.line_ended, "REPLAY ended · {at} / {total} · {view}");
        assert_eq!(r.view_player, "view: player {n}");
        assert_eq!(r.view_all, "view: whole map");
        assert_eq!(r.proven, "Replay complete");
        assert_eq!(
            r.diverged,
            "Replay diverged at the end: this build plays the game differently"
        );
        assert_eq!(
            r.unverified,
            "Replay complete: the file has no checksum, nothing was checked"
        );
        let w = &l.words;
        assert_eq!(
            (&*w.game_title, &*w.paused_title, &*w.settings_title),
            ("Staalfront", "Paused", "Settings")
        );
        assert_eq!(
            [&*w.start_match, &*w.start_sandbox, &*w.settings, &*w.quit],
            ["Match", "Sandbox", "Settings", "Quit"]
        );
        // WP9.4c: the words of the computer opponent's level, one per shipped level.
        assert_eq!(w.start_ai_match, "Match against the computer");
        assert_eq!(w.ai_level, "Computer level: {level}");
        assert_eq!(
            w.ai_level_names,
            [
                ("easy".to_owned(), "Easy".to_owned()),
                ("normal".to_owned(), "Normal".to_owned()),
                ("hard".to_owned(), "Hard".to_owned()),
                ("unfair".to_owned(), "Unfair".to_owned())
            ]
        );
        assert_eq!(w.ai_level_name("hard"), "Hard");
        assert_eq!(
            [&*w.resume, &*w.restart, &*w.main_menu, &*w.back],
            ["Resume", "Restart", "Main menu", "Back"]
        );
        assert_eq!(
            [
                &*w.tab_keys,
                &*w.tab_graphics,
                &*w.tab_accessibility,
                &*w.tab_sound
            ],
            ["Keys", "Graphics", "Accessibility", "Sound"]
        );
    }

    /// The window before there is a scene (WP11.11v).
    #[test]
    fn the_loading_block_is_pinned_and_checked() {
        let look = MenuLook::embedded();
        let l = &look.loading;
        assert_eq!(l.fill, (58, 61, 50));
        assert_eq!(
            [&*l.title, &*l.line, &*l.failed],
            [
                "Loading",
                "Preparing the ground",
                "The ground cannot be drawn"
            ]
        );
        assert_eq!(look.fill(), [58, 61, 50]);
        // A third of the light is left under the dim of 170 of 255.
        let dimmed = look.dimmed_fill();
        for (got, want) in dimmed.into_iter().zip([32_u8, 34, 27]) {
            assert!(got.abs_diff(want) <= 1, "{dimmed:?}");
        }
        for word in ["Loading", "Preparing the ground"] {
            assert!(broken(&format!("\"{word}\""), "\"\"").is_err(), "{word}");
        }
    }

    /// The bar of the loading screen: its numbers, and how its mark moves.
    #[test]
    fn the_loading_bar_is_pinned_and_checked() {
        let bar = &MenuLook::embedded().loading.bar;
        assert_eq!((bar.height_px, bar.mark_px, bar.mark_ms), (14, 5, 1600));
        // What is done is much lighter than what is not, so the parts read without colour.
        assert_eq!(bar.done.paint[1], (350, sf_ui::Color(150, 159, 167, 255)));
        assert_eq!(bar.rest.paint[1], (0, sf_ui::Color(34, 40, 43, 255)));
        // Every other number of the bar at once, as in `hud_material.rs`.
        let all = sf_data::pictures::file_hash(format!("{bar:?}").as_bytes());
        assert_eq!(sf_data::pictures::hash_text(all), "e30c8bfcdd1edfb6");
        for (from, to) in [
            ("height_px: 14,", "height_px: 0,"),
            ("mark_px: 5,", "mark_px: 0,"),
            ("mark_ms: 1600,", "mark_ms: 999,"),
        ] {
            assert!(broken(from, to).is_err(), "{to}");
        }
        // There and back in one turn, and in the middle without a clock.
        let at = |ms| bar.mark_at(Some(ms));
        assert_eq!([at(0), at(400), at(800), at(1200)], [0, 500, 1000, 500]);
        assert_eq!(at(1600 + 800), 1000);
        assert_eq!(bar.mark_at(None), 500);
    }

    #[test]
    fn text_is_filled_in_by_name() {
        assert_eq!(
            fill(
                "{key} is used for {action}.",
                &[("key", "W"), ("action", "Pan up")]
            ),
            "W is used for Pan up."
        );
        assert_eq!(fill("no places", &[("key", "W")]), "no places");
        assert_eq!(fill("{a}{a}", &[("a", "x")]), "xx");
    }

    /// The shipped file with one value changed.
    fn broken(from: &str, to: &str) -> Result<MenuLook, String> {
        assert!(
            EMBEDDED_MENU_LOOK.contains(from),
            "{from:?} is not in the file"
        );
        MenuLook::from_ron(&EMBEDDED_MENU_LOOK.replacen(from, to, 1))
    }

    /// The setup screen's block (WP15.1b-2), pinned against literals: a changed word or size fails here, and the
    /// checks refuse the blocks that cannot work.
    #[test]
    fn the_setup_screen_block_is_pinned_and_checked() {
        let k = &MenuLook::embedded().skirmish;
        assert_eq!(
            (
                k.title.as_str(),
                k.level_label.as_str(),
                k.start.as_str(),
                k.choose.as_str(),
                k.empty.as_str(),
                k.prev.as_str(),
                k.next.as_str(),
                k.page.as_str(),
                k.info.as_str(),
                k.size.as_str(),
                k.broken.as_str(),
                k.none_playable.as_str(),
            ),
            (
                "Match against the computer",
                "Computer level",
                "Start",
                "Choose",
                "No maps are listed",
                "Previous",
                "Next",
                "Page {page} of {pages}",
                "{size}, {players} players",
                "{w} x {h}",
                "This map cannot be played",
                "No map that can be played is listed",
            )
        );
        assert_eq!(k.chosen, "Chosen");
        assert_eq!((k.label_px, k.info_weight, k.choose_weight), (170, 3, 5));
        let v = &k.preview;
        assert_eq!(
            (v.side_px, v.min_rows, v.mark_px, v.you_pad_px),
            (220, 9, 9, 3)
        );
        assert_eq!(v.you, "You");
        // The start menu's own button still says what it did.
        assert_eq!(MenuLook::embedded().words.start_ai_match, k.title);
        for (from, to) in [
            ("mark_px: 9", "mark_px: 4"),
            ("mark_px: 9", "mark_px: 41"),
            ("you: \"You\"", "you: \"\""),
            ("side_px: 220", "side_px: 0"),
            ("side_px: 220", "side_px: 900"),
            ("min_rows: 9", "min_rows: 0"),
            ("choose_weight: 5", "choose_weight: 0"),
            ("page: \"Page {page} of {pages}\"", "page: \"Page {page}\""),
            ("info: \"{size}, {players} players\"", "info: \"{size}\""),
            ("size: \"{w} x {h}\"", "size: \"{w}\""),
            ("broken: \"This map cannot be played\"", "broken: \"\""),
            ("start: \"Start\",", "start: \"\","),
        ] {
            assert!(broken(from, to).is_err(), "{from} -> {to}");
        }
    }

    /// The campaign's block (WP12.8-6), pinned against literals, and the checks that refuse one that cannot work.
    #[test]
    fn the_campaign_block_is_pinned_and_checked() {
        let k = &MenuLook::embedded().campaign;
        assert_eq!(k.difficulty, "Difficulty: {level}");
        let (easy, normal, hard) = &k.difficulty_names;
        assert_eq!([&**easy, &**normal, &**hard], ["Easy", "Normal", "Hard"]);
        assert_eq!(
            [&*k.file, &*k.open, &*k.title, &*k.mission, &*k.page],
            [
                "campaign.ron",
                "Campaign",
                "Campaign: {campaign}",
                "{n}. {title}",
                "Page {page} of {pages}"
            ]
        );
        assert_eq!(
            [
                &*k.done,
                &*k.available,
                &*k.locked,
                &*k.not_built,
                &*k.broken
            ],
            [
                "Done",
                "Open",
                "Locked",
                "Not built yet",
                "Cannot be played"
            ]
        );
        assert_eq!(
            [&*k.choose, &*k.chosen, &*k.start, &*k.prev, &*k.next],
            ["Choose", "Chosen", "Start", "Previous", "Next"]
        );
        assert_eq!(
            [&*k.none_playable, &*k.cannot_start],
            [
                "No mission can be played yet",
                "This mission cannot be played"
            ]
        );
        assert_eq!(
            [
                &*k.progress_broken,
                &*k.progress_newer,
                &*k.progress_unreadable,
                &*k.progress_unsaved
            ],
            [
                "Progress file is broken; a win starts a new one and keeps a copy",
                "Progress is from a newer game; a win starts a new file, copy kept",
                "Progress file cannot be read now; it stays as it is",
                "Progress could not be saved; it counts until you quit"
            ]
        );
        assert_eq!(
            (k.label_px, k.place_weight, k.state_weight, k.choose_weight),
            (200, 7, 3, 3)
        );
        let e = &k.result;
        assert_eq!(
            [&*e.won, &*e.lost, &*e.won_line, &*e.lost_line],
            [
                "Mission accomplished",
                "Mission failed",
                "The objectives of this mission are met.",
                "The mission is lost. The front will need another way."
            ]
        );
        assert_eq!(
            [&*e.time, &*e.own_losses, &*e.enemy_losses, &*e.short],
            [
                "Time",
                "Own losses",
                "Enemy losses",
                "Time {time} · Own losses {own} · Enemy losses {enemy}"
            ]
        );
        assert_eq!(
            [&*e.forward, &*e.again, &*e.missions],
            ["Continue", "Try again", "Missions"]
        );
        assert_eq!(
            (e.width_px, e.label_px, e.delay_ticks, e.closing_ticks),
            (640, 170, 40, 40)
        );
        for (from, to) in [
            ("file: \"campaign.ron\"", "file: \"settings.ron\""),
            ("file: \"campaign.ron\"", "file: \"../campaign.ron\""),
            ("file: \"campaign.ron\"", "file: \"campaign\""),
            ("open: \"Campaign\"", "open: \"\""),
            ("title: \"Campaign: {campaign}\"", "title: \"Campaign\""),
            ("mission: \"{n}. {title}\"", "mission: \"{title}\""),
            ("not_built: \"Not built yet\"", "not_built: \"\""),
            ("place_weight: 7", "place_weight: 0"),
            ("width_px: 640", "width_px: 0"),
            ("short: \"Time {time} · ", "short: \""),
            ("own_losses: \"Own losses\"", "own_losses: \"\""),
        ] {
            assert!(broken(from, to).is_err(), "{from} -> {to}");
        }
    }

    /// The times of the load list are UTC and the list must say so; the busy-delete text needs the name.
    #[test]
    fn the_list_texts_keep_utc_and_their_placeholders() {
        let shipped = MenuLook::embedded();
        assert_eq!(shipped.words.saves_when, "{date} {time} UTC");
        assert_eq!(
            shipped.words.saves_delete_busy,
            "{name} is still being saved; try again in a moment"
        );
        assert!(
            broken(
                "saves_when: \"{date} {time} UTC\"",
                "saves_when: \"{date} {time}\""
            )
            .is_err()
        );
        assert!(
            broken(
                "saves_delete_busy: \"{name} is still",
                "saves_delete_busy: \"it is still"
            )
            .is_err()
        );
    }

    #[test]
    fn a_look_that_cannot_work_is_refused() {
        const SCALES: &str = "ui_scales: [0.75, 1.0, 1.25, 1.5, 2.0]";
        const CAPS: &str = "[None, Some(30), Some(60), Some(120), Some(144)]";
        assert!(broken("width_px: 760", "width_px: 0").is_err());
        assert!(broken("height_px: 38", "height_px: 0").is_err());
        assert!(broken("columns: 2", "columns: 0").is_err());
        assert!(broken("columns: 2", "columns: 9").is_err());
        assert!(broken(SCALES, "ui_scales: [1.0, 0.75]").is_err());
        assert!(broken(SCALES, "ui_scales: [1.0, 9.0]").is_err());
        // The default (1.0) must be a choice.
        assert!(broken(SCALES, "ui_scales: [0.75, 1.25]").is_err());
        assert!(broken(CAPS, "[None, Some(60), Some(30)]").is_err());
        assert!(broken(CAPS, "[Some(30)]").is_err());
        // The menu key cannot be a row, and a row cannot be there twice.
        assert!(broken("action: CameraPanUp,", "action: Quit,").is_err());
        assert!(broken("action: CameraPanDown,", "action: CameraPanUp,").is_err());
        assert!(broken("label: \"Pan up\"", "label: \"\"").is_err());
        // A word that is missing, a field that is unknown, text that is not RON.
        assert!(broken("quit: \"Quit\",", "").is_err());
        assert!(broken("dim: (0, 0, 0, 170),", "dim: (0, 0, 0, 170), colour: 1,").is_err());
        assert!(MenuLook::from_ron("not ron").is_err());
        // Every shipped AI level has a word, and only those (WP9.4c).
        assert!(broken(", (\"hard\", \"Hard\")", "").is_err());
        assert!(
            broken(
                "(\"hard\", \"Hard\")",
                "(\"hard\", \"Hard\"), (\"brutal\", \"Brutal\")"
            )
            .is_err()
        );
        assert!(broken("(\"hard\", \"Hard\")", "(\"hard\", \"\")").is_err());
        assert!(broken("Computer level: {level}", "Computer level").is_err());
        // The unchanged file is fine.
        assert!(broken("width_px: 760", "width_px: 760").is_ok());
    }

    /// A replay block that cannot work is refused when the file is read (WP13.2b): jumps that are no jumps, a name
    /// for fewer or more speeds than there are, a line without a place that the game fills in.
    #[test]
    fn a_replay_block_that_cannot_work_is_refused() {
        assert!(broken("jump_minutes: (1, 5)", "jump_minutes: (0, 5)").is_err());
        assert!(broken("jump_minutes: (1, 5)", "jump_minutes: (5, 5)").is_err());
        assert!(broken("jump_minutes: (1, 5)", "jump_minutes: (5, 1)").is_err());
        assert!(broken("\"8x\", \"max\"]", "\"max\"]").is_err());
        assert!(broken("\"8x\", \"max\"]", "\"8x\", \"max\", \"16x\"]").is_err());
        assert!(broken("\"0.5x\", \"1x\"", "\"\", \"1x\"").is_err());
        assert!(broken("verdict_px: 22", "verdict_px: 0").is_err());
        assert!(broken("announcer_max_speed: Two", "announcer_max_speed: Fast").is_err());
        assert!(broken("view: player {n}", "view: player").is_err());
        assert!(broken("({measured}) · {at}", "{at}").is_err());
        assert!(broken("REPLAY paused · {at} / {total}", "REPLAY paused · {at}").is_err());
        assert!(broken("proven: \"Replay complete\"", "proven: \"\"").is_err());
        // The unchanged block is fine.
        assert!(broken("verdict_px: 22", "verdict_px: 22").is_ok());
    }

    #[test]
    fn a_saves_block_that_cannot_work_is_refused() {
        // A file or folder name must be one plain name: no path parts, no dot names, not empty.
        for bad in ["a/b.sfsg", "a\\b.sfsg", "..", ".", ""] {
            let to = format!("quick_file: \"{bad}\"");
            assert!(
                broken("quick_file: \"quick.sfsg\"", &to).is_err(),
                "{bad:?}"
            );
            let to = format!("folder: \"{bad}\"");
            assert!(broken("folder: \"saves\"", &to).is_err(), "{bad:?}");
            let to = format!("auto_files: [\"auto1.sfsg\", \"{bad}\"]");
            assert!(
                broken(
                    "auto_files: [\"auto1.sfsg\", \"auto2.sfsg\", \"auto3.sfsg\"]",
                    &to
                )
                .is_err(),
                "{bad:?}"
            );
        }
        // 1 to 9 rotating files, all different from each other and from the quick file.
        assert!(
            broken(
                "auto_files: [\"auto1.sfsg\", \"auto2.sfsg\", \"auto3.sfsg\"]",
                "auto_files: []"
            )
            .is_err()
        );
        assert!(
            broken(
                "\"auto2.sfsg\", \"auto3.sfsg\"",
                "\"auto1.sfsg\", \"auto3.sfsg\""
            )
            .is_err()
        );
        assert!(broken("\"auto3.sfsg\"]", "\"quick.sfsg\"]").is_err());
        // The last match's file: a plain name, none of the others, named on the list as LastMatch.
        for bad in ["a/b.sfsg", "..", "", "quick.sfsg", "auto2.sfsg"] {
            let to = format!("last_file: \"{bad}\"");
            assert!(
                broken("last_file: \"last_match.sfsg\"", &to).is_err(),
                "{bad:?}"
            );
        }
        assert!(
            broken(
                "last_file: \"last_match.sfsg\"",
                "last_file: \"other.sfsg\""
            )
            .is_err()
        );
        assert!(broken("kind: LastMatch", "kind: Other").is_err());
        assert!(broken("watch_weight: 5", "watch_weight: 0").is_err());
        assert!(broken("list: (width_px: 900", "list: (width_px: 0").is_err());
        assert!(
            broken(
                "watch_failed: \"Cannot watch: {why}\"",
                "watch_failed: \"Cannot watch\""
            )
            .is_err()
        );
        assert!(broken("notice_ms: 3000", "notice_ms: 0").is_err());
        assert!(broken("autosave_minutes_max: 60", "autosave_minutes_max: 0").is_err());
        // The shipped default (5) must be within the maximum.
        assert!(broken("autosave_minutes_max: 60", "autosave_minutes_max: 4").is_err());
        assert!(broken("autosave_minutes_max: 60", "autosave_minutes_max: 90").is_ok());
    }

    /// WP0.117: `Words` reads itself by hand. The refusals are the texts the derived code gave (the place in the
    /// file, in front of the first `: `, is left out).
    #[test]
    fn the_words_refuse_what_the_derived_code_refused() {
        const QUIT: &str = "quit: \"Quit\",";
        const NAMES: &str = "ai_level_names:";
        for (from, to, want) in [
            (QUIT, "", "Unexpected missing field named `quit` in `Words`"),
            (
                QUIT,
                "quit: \"Quit\", quit: \"Quit\",",
                "Unexpected duplicate field named `quit` in `Words`",
            ),
            (
                QUIT,
                "quit: \"Quit\", quitt: \"Quit\",",
                "Unexpected field named `quitt` in `Words`, expected one of `",
            ),
            (QUIT, "quit: 3,", "Expected string"),
            (
                NAMES,
                "ai_level_names: [], ai_level_names:",
                "Unexpected duplicate field named `ai_level_names` in `Words`",
            ),
            (
                NAMES,
                "ai_level_namez:",
                "Unexpected field named `ai_level_namez` in `Words`, expected one of `",
            ),
        ] {
            let error = broken(from, to).unwrap_err();
            let (_, text) = error.split_once(": ").expect("a place and a text");
            assert!(text.starts_with(want), "{to}: {error}");
        }
    }

    /// Every text of the file lands in the field of its own name, in whatever order the file has them (WP0.117).
    #[test]
    fn every_word_lands_in_its_own_field() {
        let texts = &Words::FIELDS[1..];
        assert_eq!((Words::FIELDS[0], texts.len()), ("ai_level_names", 100));
        let mut fields: Vec<String> = texts.iter().map(|f| format!("{f}: \"<{f}>\"")).collect();
        fields.push("ai_level_names: [(\"a\", \"A\")]".into());
        fields.reverse();
        let words: Words = ron::from_str(&format!("({})", fields.join(", "))).unwrap();
        assert_eq!(words.ai_level_names, [("a".to_owned(), "A".to_owned())]);
        let shown = format!("{words:?}");
        for f in texts {
            assert!(shown.contains(&format!(" {f}: \"<{f}>\"")), "{f}: {shown}");
        }
    }
}
