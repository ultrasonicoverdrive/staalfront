//! The in-game HUD (WP1.12, the low deck of WP11.17i, in dark steel since WP11.17n,
//! `docs/rules/hud.md`): the map block with the power gauge and the control groups bottom left, the
//! selection beside it and the build deck with the credits bottom right, all of one height; at the top the
//! plate with the time and the units, the alert and the mission text, and the notices. Where each stands is [`crate::hud_layout`], computed once per frame; drawing and hit tests read
//! the same rectangles. What they are made of is [`crate::hud_material`].
//!
//! Frame order in `main.rs`: [`Hud::frame`] builds the UI from this frame's
//! input and may move the camera (minimap click); the camera then asks
//! [`Hud::wheel_consumed`] and [`Hud::middle_captured`] so a press, drag or
//! wheel that belongs to the UI never reaches it; [`Hud::draw`] renders the
//! scene with the UI on top.
//!
//! Every block keeps the margin of `hud.ron` from the frame and never less than the edge-scroll band
//! (`input.ron`, 4 px) from a window edge, on all four sides.

use std::path::Path;

use crate::sim_snapshot::SimSnapshot;
use sf_data::map::Map;
use sf_engine::Context;
use sf_engine::winit::event::MouseButton as WinitButton;
use sf_math::render_bridge::vec2_cells_to_metres;
use sf_render::camera::DVec2;
use sf_render::{Camera, RenderError, Renderer};
use sf_ui::{
    Color, Cut, Minimap, MouseButton, Rect, Ui, UiConfig, UiInput, UiRenderer, fov_polygon,
};

use crate::hud_layout::{self, FrameMode, HudLayout};
use crate::hud_material::{FACE, measure, shipped as material};
use crate::hud_mounts::{PlateSizes, notice_plate, text_plate};
use crate::menu::{Item, Menu};

/// Rows the game's UI atlas is given up front (WP11.17g): with the fixed width 1024 a square of
/// 4 MiB that holds the glyphs, the skin, the grain, the cursors and the minimap's slot; the build
/// pictures have a texture array of their own. An engine constant (a texture size, not a look);
/// pinned by `the_game_ui_reserves_1024_square`.
const ATLAS_ROWS: u32 = 1024;
/// The least distance the verdict strip of a replay keeps from the window's edges, logical pixels.
const EDGE: f32 = 6.0;

/// The text size (physical pixels) and the strip width (logical pixels) of a verdict whose text is `text_w` physical
/// pixels wide at `px0`: the strip is as wide as the text and a `pad` (logical) on each side need, at least `bar_width`;
/// when even the window is too narrow for that the text is made smaller until it fits (WP13.2b).
fn verdict_fit(
    text_w: f32,
    px0: f32,
    scale: f32,
    pad: f32,
    bar_width: f32,
    screen_w: f32,
) -> (f32, f32) {
    let room = screen_w - 2.0 * (EDGE + pad) * scale;
    let (mut px, mut w) = (px0, text_w);
    if w > room && room > 0.0 {
        px = (px0 * room / w).floor().max(1.0);
        w = text_w * px / px0;
    }
    (px, bar_width.max(w / scale + 2.0 * pad))
}

/// Colors of the four players' unit dots (same order as the unit styles).
const OWNER_DOTS: [Color; 4] = [
    Color(230, 70, 60, 255),
    Color(70, 130, 240, 255),
    Color(240, 210, 70, 255),
    Color(80, 210, 110, 255),
];

/// The colour of a player's dot on the minimap: of `dots`, the player's own set
/// ([`crate::palette::minimap_dots`]), else the standard one. The menu marks the start places with it too.
pub fn dot_color(dots: Option<&[Color]>, owner: u8) -> Color {
    let dots = dots.filter(|d| !d.is_empty()).unwrap_or(&OWNER_DOTS);
    dots[usize::from(owner) % dots.len()]
}

/// What a replay shows in the notice strip (WP13.2b): its line, and once it has ended the verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayHud {
    /// "REPLAY 4x (3.6x) · 12:40 / 30:00 · view: player 0".
    pub line: String,
    /// The verdict, in the colour of its kind and at its text size; `None` while the replay plays.
    pub verdict: Option<VerdictHud>,
}

/// The verdict of a replay on the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerdictHud {
    pub text: String,
    pub colour: (u8, u8, u8, u8),
    /// Logical pixels.
    pub px: u16,
}

/// What the HUD shows besides the deck. The developer numbers (frames per second, units, tick) are
/// not here: the F1 panel shows them (WP11.17i).
#[derive(Clone, Debug, Default)]
pub struct HudStats {
    /// Own units selected (WP3.3).
    pub selected: u32,
    /// A unit of someone else is being inspected (and nothing of ours is
    /// selected).
    pub inspecting: bool,
    /// A line of the notice strip: what is being built and whether the ghost's place is
    /// allowed (WP6.2). Nothing while no structure is chosen.
    pub build_line: Option<String>,
    /// A line for what a save or a load did, under the build line (or first in the notice strip): "Game
    /// saved", or why it was refused (WP13.3a). It goes away by itself (`saves.notice_ms`).
    pub notice_line: Option<String>,
    /// The credits of the local player and whether a build waits for them (WP7.4); `None` in a
    /// world without money rules.
    pub money: Option<crate::money_view::MoneyHud>,
    /// The queue readout of the selected factory (WP6.5), shown in the selection slot; empty when none
    /// is selected.
    pub production: Vec<crate::production_view::Line>,
    /// The selection panel (WP11.17i part two): the picture, name, health and state of one thing, the
    /// pictures of a group, a factory's queue as tiles. `None` = the text readout alone (the crowd
    /// scene, a replay, a test that builds `stats` by hand).
    pub panel: Option<crate::selection_panel::Panel>,
    /// The result of the match once it is decided (WP7.6); `None` before, and in a world without a
    /// match. The banner is drawn from it ([`crate::match_view::draw_result`]).
    pub result: Option<sf_sim::MatchResult>,
    /// The sidebar of this frame (WP11.1); `None` in a scene without building and production (the
    /// crowd). It then replaces the credits readout in the corner.
    pub sidebar: Option<crate::sidebar::SidebarModel>,
    /// The lines of a replay (WP13.2b); `None` in a game that is played.
    pub replay: Option<ReplayHud>,
    /// The mission's messages that stand now, oldest first (WP10.3a, [`crate::mission_notes`]).
    pub mission_lines: Vec<String>,
    /// The mission's objectives (WP12.8-8, [`crate::objectives`]); `None` without them.
    pub objectives: Option<crate::objectives::Objectives>,
    /// The time of the match, for the plate at the top; `None` = no plate.
    pub clock: Option<String>,
    /// How many units the player has; `None` where nobody plays (a replay).
    pub units: Option<u32>,
    /// The alert that stands now ([`crate::alerts`]).
    pub alert: Option<String>,
    /// The clock of what moves in the HUD, in milliseconds: the radar's beam and [`crate::hud_motion`]. `None` =
    /// no beam, and everything at its end at once ("Reduce motion").
    pub motion_ms: Option<u64>,
    /// The control groups; `None` where nobody plays.
    pub groups: Option<crate::hud_mounts::GroupCells>,
    /// The command buttons of what is selected ([`crate::command_bar`]); they stand in the panel.
    pub commands: Option<crate::command_bar::CommandBar>,
}

pub struct Hud {
    ui: Ui,
    gpu: Option<UiRenderer>,
    minimap: Option<Minimap>,
    show_dots: bool,
    /// The tab and scroll of the sidebar (WP11.1).
    sidebar: crate::sidebar_view::SidebarState,
    /// What the sidebar's clicks asked for in the last frame; the runner takes them.
    sidebar_actions: Vec<crate::sidebar::Action>,
    /// The control group whose cell was clicked in the last frame; the runner takes it.
    group_click: Option<usize>,
    /// The command button that was pressed in the last frame; the runner takes it.
    command_click: Option<crate::command_bar::CommandButton>,
    /// The edge-scroll band of `input.ron`, in physical pixels: the sidebar keeps out of it.
    edge_band: f32,
    /// `ui.ron` as it is on disk; the UI runs with its scale times [`Hud::set_user_scale`] (WP11.5a).
    base_config: UiConfig,
    user_scale: f32,
    /// The dots of the minimap in the player's own set of colours (WP11.5a); `None` = [`OWNER_DOTS`].
    dots: Option<Vec<Color>>,
    /// What the menu's clicks asked for in the last frame; the runner takes them.
    menu_actions: Vec<Item>,
    /// The build pictures of both factions, in the UI's picture array.
    pictures: Option<crate::sidebar_pictures::PictureSet>,
    /// They could not be read: said once, not tried again.
    pictures_failed: bool,
    /// The faction whose pictures the deck shows and the tint of its team area.
    active_pictures: Option<(sf_data::units::Faction, Color)>,
    /// The player's side: its colour is the line along the blocks.
    side: Option<sf_data::units::Faction>,
    /// The scale of what the game draws over the field (strategic icons, their click size): the window's
    /// scale factor and the settings, without the HUD's own growth with the window's height.
    world_scale: f32,
    /// Which mission lines of the last frame the panel cut ([`crate::mission_notes::Drawn::cut`]).
    mission_cut: u32,
    /// The list of objectives is folded to its head, and the panel of the last frame.
    objectives_folded: bool,
    objectives: crate::objectives::Drawn,
    /// The kind whose portrait stood for the group in the last frame ([`crate::selection_panel::Group::leader`]).
    leader: Option<sf_sim::Kind>,
    /// The blocks of the last frame.
    layout: Option<HudLayout>,
    /// Where the HUD's frame stands on a window wider than 16:9 (the default: centred).
    frame_mode: FrameMode,
    /// `--no-hud`: the frame builds nothing but the menu.
    hidden: bool,
}

/// `assets/config/ui.ron`, or the defaults when it is missing or broken.
fn load_config(assets: &Path) -> UiConfig {
    let path = assets.join("config/ui.ron");
    match std::fs::read_to_string(&path) {
        Ok(text) => UiConfig::from_ron_str(&text).unwrap_or_else(|e| {
            eprintln!(
                "sf_game: {} ({e}); using default UI settings",
                path.display()
            );
            UiConfig::default()
        }),
        Err(e) => {
            eprintln!(
                "sf_game: {} ({e}); using default UI settings",
                path.display()
            );
            UiConfig::default()
        }
    }
}

/// The width of the edge-scroll band in `input.ron` (`edge_margin`), or the engine's default.
fn load_edge_band(assets: &Path) -> f32 {
    sf_engine::Bindings::load(&assets.join("config/input.ron"))
        .unwrap_or_else(|_| sf_engine::Bindings::builtin())
        .edge_margin as f32
}

/// This frame's pointer input in the UI's terms.
fn ui_input(ctx: &Context) -> UiInput {
    let input = ctx.input();
    let buttons = [WinitButton::Left, WinitButton::Middle, WinitButton::Right];
    let mut out = UiInput {
        cursor: input.cursor().map(|(x, y)| (x as f32, y as f32)),
        wheel: input.wheel_delta(),
        ..UiInput::default()
    };
    for (i, b) in buttons.into_iter().enumerate() {
        out.down[i] = input.button_down(b);
        out.pressed[i] = input.button_pressed(b);
        out.released[i] = input.button_released(b);
    }
    out
}

/// Makes the GPU side of a [`Hud`] for `renderer`, on any thread: the driver compiles its shader for a second, so the
/// start does it beside the rest (WP11.11v).
pub fn ui_renderer(renderer: &Renderer) -> impl FnOnce() -> UiRenderer + Send + use<> {
    let (device, format) = (renderer.gpu().device.clone(), renderer.color_format());
    move || {
        let lap = sf_render::StartLap::new("UI pipeline");
        let ui = UiRenderer::new(&device, format);
        drop(lap);
        sf_render::trace_start("the UI pipeline is made");
        ui
    }
}

impl Hud {
    pub fn new(assets: &Path) -> Self {
        let base_config = load_config(assets);
        let mut ui = Ui::new(base_config.clone());
        // One 1024 x 1024 atlas for the whole HUD from the start (WP11.17g), the minimap's slot
        // taken first: at the usual sizes it never grows, so its texture is made once (`ATLAS_ROWS`).
        ui.reserve_atlas_height(ATLAS_ROWS);
        if !ui.reserve_minimap(sf_ui::MOST_SIDE) || !ui.reserve_marks() {
            eprintln!("sf_game: the UI atlas has no room for the map");
        }
        if !ui.set_grain(&material().grain) {
            eprintln!("sf_game: the UI atlas has no room for the grain of the plates");
        }
        if !ui.set_rings(&crate::selection_view::ring_look()) {
            eprintln!("sf_game: the UI atlas has no room for the selection rings");
        }
        ui.keep_atlas();
        Self {
            ui,
            gpu: None,
            minimap: None,
            show_dots: true,
            sidebar: crate::sidebar_view::SidebarState::default(),
            sidebar_actions: Vec::new(),
            command_click: None,
            group_click: None,
            edge_band: load_edge_band(assets),
            base_config,
            user_scale: 1.0,
            dots: None,
            menu_actions: Vec::new(),
            pictures: None,
            pictures_failed: false,
            active_pictures: None,
            side: None,
            world_scale: 1.0,
            layout: None,
            frame_mode: FrameMode::default(),
            mission_cut: 0,
            objectives_folded: false,
            objectives: crate::objectives::Drawn::default(),
            leader: None,
            hidden: false,
        }
    }

    /// The deck shows the build pictures of `faction` (WP11.17h), their team area tinted `tint`. The first
    /// call reads the pictures of both factions from the asset root; later calls only choose. When they
    /// cannot be read the coloured tiles stay, said once on stderr.
    pub fn set_sidebar_pictures(&mut self, faction: sf_data::units::Faction, tint: Color) {
        let root = || sf_engine::AssetRoot::resolve().root().to_path_buf();
        if let Some(e) = self.set_sidebar_pictures_from(root, faction, tint) {
            eprintln!("sf_game: the build pictures: {e}; the coloured tiles stay");
        }
    }

    /// [`Hud::set_sidebar_pictures`] with the asset root `assets`, asked for only when the pictures are
    /// read. Returns the error to report, once.
    pub fn set_sidebar_pictures_from(
        &mut self,
        assets: impl FnOnce() -> std::path::PathBuf,
        faction: sf_data::units::Faction,
        tint: Color,
    ) -> Option<String> {
        self.active_pictures = Some((faction, tint));
        self.side = Some(faction);
        if self.pictures.is_some() || self.pictures_failed {
            return None;
        }
        let _lap = sf_render::StartLap::new("build pictures of the HUD");
        match crate::sidebar_pictures::PictureSet::load(&assets(), &mut self.ui) {
            Ok(set) => {
                if let Some(e) = set.missing_portrait() {
                    eprintln!("sf_game: a portrait: {e}; the picture of the deck stands for it");
                }
                self.pictures = Some(set);
                None
            }
            Err(e) => {
                self.pictures_failed = true;
                Some(e)
            }
        }
    }

    /// The build pictures the deck draws now, if any.
    pub fn sidebar_pictures(&self) -> Option<crate::sidebar_pictures::Pictures<'_>> {
        let (faction, tint) = self.active_pictures?;
        let set = self.pictures.as_ref()?;
        Some(crate::sidebar_pictures::Pictures { set, faction, tint })
    }

    /// Re-read `ui.ron` (hot reload).
    pub fn reload_config(&mut self, assets: &Path) {
        self.base_config = load_config(assets);
        self.apply_config();
    }

    /// "HUD position": `true` = the HUD at the edges of a window wider than 16:9, else in its centred
    /// 16:9 frame (the setting `hud_edges`).
    pub fn set_hud_edges(&mut self, edges: bool) {
        self.frame_mode = if edges {
            FrameMode::Edges
        } else {
            FrameMode::Centred
        };
    }

    /// `--no-hud`: with `true` [`Hud::frame`] builds nothing but the menu (no deck, no blocks, no
    /// notices, no result banner, no pictures read), and the play rectangle is the whole window.
    pub fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
    }

    /// Which mission lines the last frame could not show whole because the panel of what is selected stands
    /// under them ([`crate::mission_notes::Drawn::cut`]).
    pub fn mission_cut(&self) -> u32 {
        self.mission_cut
    }

    /// Whether `--no-hud` is on: nothing of [`HudStats`] is drawn.
    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    /// The UI scale of the player's settings (WP11.5a): everything the HUD draws, the sidebar and the
    /// menus included, is scaled by `ui.ron`'s scale times this (and the window's DPI factor). The
    /// sidebar keeps out of the edge-scroll band at any scale ([`crate::sidebar_layout::layout`]).
    pub fn set_user_scale(&mut self, scale: f32) {
        self.user_scale = scale;
        self.apply_config();
    }

    fn apply_config(&mut self) {
        let mut config = self.base_config.clone();
        config.scale *= self.user_scale;
        self.ui.set_config(config);
    }

    /// The dots of the minimap in these colours (one per player), or `None` for the standard ones.
    pub fn set_owner_dots(&mut self, dots: Option<Vec<Color>>) {
        self.dots = dots.filter(|d| !d.is_empty());
    }

    /// The colour of a player's dot now (tests read it).
    pub fn owner_dot(&self, owner: u8) -> Color {
        dot_color(self.dots.as_deref(), owner)
    }

    /// The minimap of another map (a new scene, WP11.5a). The next frame paints it.
    pub fn rebake_minimap(&mut self, renderer: &Renderer, map: &Map) {
        if self.gpu.is_some() {
            let _lap = sf_render::StartLap::new("minimap picture");
            self.minimap = Some(Minimap::new(map, crate::radar_look::shipped()));
        } else {
            self.attach(renderer, map);
        }
    }

    /// What the menu's clicks of the last frame asked for; taken once.
    pub fn take_menu_actions(&mut self) -> Vec<Item> {
        std::mem::take(&mut self.menu_actions)
    }

    /// Create the GPU side and the minimap of `map`.
    pub fn attach(&mut self, renderer: &Renderer, map: &Map) {
        self.attach_ui(ui_renderer(renderer)());
        self.rebake_minimap(renderer, map);
    }

    /// The GPU side alone, made before: enough for a menu. The minimap comes with [`Hud::rebake_minimap`].
    pub fn attach_ui(&mut self, ui: UiRenderer) {
        self.gpu = Some(ui);
    }

    /// How much ore single cells of the minimap hold (WP7.1), `(x, y, 0 to 1)`.
    pub fn set_minimap_ore(&mut self, cells: &[(u32, u32, f32)]) {
        if let Some(minimap) = &mut self.minimap {
            minimap.set_ore(cells);
        }
    }

    /// Lays the fog of war over the minimap, or takes it off (`None`) (WP8.4). Call when the snapshot's
    /// fog version changed, not every frame.
    pub fn set_minimap_fog(&mut self, states: Option<&[u8]>) {
        if let Some(minimap) = &mut self.minimap {
            minimap.set_fog(states);
        }
    }

    /// Build this frame's UI. A click or drag on the minimap moves `camera`. With a `menu` open (WP11.5a)
    /// the game's panels are built with an input that sees nothing, so nothing under the menu can be
    /// hovered or clicked, and the menu is drawn over them with the real input; what it was clicked
    /// for is [`Hud::take_menu_actions`].
    pub fn frame(
        &mut self,
        ctx: &Context,
        camera: &mut Camera,
        snap: &SimSnapshot,
        ghosts: &crate::fog_view::GhostBook,
        stats: HudStats,
        menu: Option<&Menu>,
    ) {
        let size = ctx.size();
        self.frame_from(
            ui_input(ctx),
            (size.width, size.height),
            ctx.scale_factor(),
            camera,
            snap,
            ghosts,
            stats,
            menu,
        );
    }

    /// [`Hud::frame`] from the window's pointer input, size (physical pixels) and scale factor
    /// instead of the engine's context (WP11.17g: the full-frame draw-call test builds the game's
    /// own frame with it).
    #[allow(clippy::too_many_arguments)]
    pub fn frame_from(
        &mut self,
        real: UiInput,
        window: (u32, u32),
        scale_factor: f64,
        camera: &mut Camera,
        snap: &SimSnapshot,
        ghosts: &crate::fog_view::GhostBook,
        stats: HudStats,
        menu: Option<&Menu>,
    ) {
        let (width, height) = window;
        self.world_scale = self.ui.config().effective_scale(scale_factor);
        // With a menu open the game's panels are built blind (the input they get sees nothing).
        let input = crate::menu_view::begin_frame(
            &mut self.ui,
            real,
            (width, height),
            hud_scale_factor(window, scale_factor),
            menu.is_some(),
        );
        // Where every block stands, once for the frame: drawing and hit tests read these rectangles.
        let hud = self.lay_out(window, scale_factor, stats.sidebar.is_some());
        self.mission_cut = 0;
        self.objectives = crate::objectives::Drawn::default();
        if self.hidden {
            // `--no-hud`: only the menu is drawn, with the real pointer.
            self.layout = Some(hud);
            self.sidebar_actions.clear();
            self.group_click = None;
            self.command_click = None;
            self.menu_actions = crate::menu_view::finish_frame(&mut self.ui, real, menu)
                .into_iter()
                .collect();
            return;
        }
        self.layout = Some(hud.clone());
        self.ui.set_motion(stats.motion_ms);
        // The whole HUD at its own scale, the notice lines, the toggle and the banner included; only the
        // menu over it keeps the scale of the settings.
        let ui_scale = self.ui.set_frame_scale(hud.scale);
        if let Some(side) = self.side {
            // The colour-blind set has a pair of its own.
            let sides = match &self.dots {
                Some(_) => &material().sides_safe,
                None => &material().sides,
            };
            self.ui.set_side(sides.of(side));
        }
        if let Some(clock) = &stats.clock {
            crate::hud_mounts::centre(&mut self.ui, &hud, clock, stats.units, self.edge_band);
        }
        let mut above = self.notice_strip(&stats, &hud);
        let ui = &mut self.ui;
        // While the slot shows a readout, the mission lines over it leave it room for two rows.
        let readout = stats.selected > 0 || stats.inspecting || !stats.production.is_empty();
        // The panel of what is selected keeps its whole place: the message is cut to its first row for it.
        let max_bottom = hud
            .selection_slot
            .filter(|s| readout && hud.mission.x < s.right() && s.x < hud.mission.right())
            .map(|s| {
                let gutter = f32::from(hud_layout::shipped_look().gutter_px) * hud.scale;
                if stats.panel.is_some() {
                    return s.y - gutter;
                }
                let two = crate::production_view::rows_height(
                    2,
                    crate::production_view::shipped_look(),
                    hud.scale,
                );
                s.bottom() - two - gutter
            });
        let mission = crate::mission_notes::draw_in(
            ui,
            stats.alert.as_deref(),
            &stats.mission_lines,
            hud.mission,
            &PlateSizes::of(&hud.metrics.mission, hud.scale),
            max_bottom,
        );
        self.mission_cut = mission.cut;
        if let Some(objectives) = &stats.objectives {
            above.extend(mission.at);
            above.extend(stats.clock.is_some().then_some(hud.centre));
            let folded = self.objectives_folded;
            let drawn = crate::objectives::draw(ui, &input, objectives, &hud, folded, &above);
            self.objectives_folded ^= drawn.clicked;
            self.objectives = drawn;
        }
        self.draw_panels(&input, &stats, &hud, mission.at);
        let ui = &mut self.ui;
        let mut menu_actions = Vec::new();
        if crate::match_view::draw_result(ui, stats.result, crate::commands::LOCAL_PLAYER)
            && menu.is_none()
        {
            // The match is decided: Restart and Main menu stand under the banner (WP11.5a).
            let bottom = crate::match_view::shipped_look().banner;
            let bottom = bottom.top_px.saturating_add(bottom.height_px);
            menu_actions.extend(crate::menu_view::result_buttons(
                ui,
                crate::menu_look::MenuLook::embedded(),
                bottom,
            ));
        }

        // The map block, bottom left: the control groups mounted on it, the map in its well with the dots
        // toggle over its corner, and the power gauge.
        self.group_click = None;
        if let (Some(minimap), Some(block)) = (&mut self.minimap, hud.minimap) {
            let m = material();
            if let Some(cells) = &stats.groups {
                self.group_click = crate::hud_mounts::groups(ui, &input, &hud, &block, cells);
            }
            ui.block_rect(block.block);
            ui.painted(block.block, &m.block, Cut::None);
            ui.painted(block.map, &m.well, Cut::None);
            // The toggle takes the pointer before the map under it does.
            let toggle = ui.area("toggle-dots", block.toggle);
            let over = input
                .cursor
                .is_some_and(|(x, y)| block.toggle.contains(x, y));
            if toggle.released && over {
                self.show_dots = !self.show_dots;
            }
            let map = minimap.map_size();
            let fov = fov_polygon(camera, (width as f32, height as f32), map);
            let palette = self.dots.as_deref();
            let radar = crate::radar_look::shipped();
            // Only what the local player sees, and the ghosts of structures it saw (WP8.4).
            let marks = self.show_dots.then(|| {
                let marks = crate::fog_view::map_marks(snap, ghosts, radar.marks.large_cells);
                marks.map(move |m| {
                    let [x, z] = vec2_cells_to_metres(m.pos);
                    sf_ui::Mark {
                        at: (x, z),
                        kind: m.kind,
                        side: m.side,
                        color: match m.owner {
                            Some(owner) => dot_color(palette, owner),
                            None => radar.marks.ghost,
                        },
                    }
                })
            });
            let line = hud.scale.round().max(1.0);
            let clicked = ui.minimap_in(
                minimap,
                radar,
                "minimap",
                block.map,
                block.map.inset(line),
                sf_ui::MapShow {
                    fov: &fov,
                    marks: marks.into_iter().flatten(),
                    sweep: stats.motion_ms.map(|ms| radar.sweep.turn(ms)),
                    compact: hud.compact,
                },
            );
            ui.painted(block.map, &m.map_edge, Cut::None);
            let power = stats.sidebar.as_ref().and_then(|s| s.power);
            crate::hud_mounts::gauge(ui, &hud, block.gauge, power);
            let mark = ui.mark();
            let on = self.show_dots;
            let ink = crate::sidebar_view::button_plate(
                ui,
                ("toggle", 0),
                block.toggle,
                (true, on),
                over,
            );
            let sign = f32::from(hud.metrics.minimap.toggle_sign_px) * hud.scale;
            let (tx, ty) = block.toggle.center();
            let at = Rect::new(tx - sign * 0.5, ty - sign * 0.5, sign, sign);
            ui.sign(sf_ui::Sign::Marks, at, ink);
            crate::hud_motion::press(ui, ("toggle press", 0), block.toggle, mark, hud.scale);
            if let Some((x, z)) = clicked {
                // A click puts the spot in the middle of the part of the window the player plays in,
                // not under the deck.
                let target = DVec2::new(f64::from(x), f64::from(z));
                camera.set_focus(hud_layout::focus_for(camera, target, hud.play, hud.window));
            }
        }
        if let Some(block) = hud.minimap.filter(|_| self.minimap.is_some())
            && input
                .cursor
                .is_some_and(|(x, y)| block.toggle.contains(x, y))
        {
            let mark = self.ui.mark();
            crate::hud_mounts::toggle_tip(&mut self.ui, &hud, &block, self.show_dots);
            crate::hud_motion::tooltip(&mut self.ui, mark, hud.scale);
        }
        // What went since the last frame fades, under the menu.
        self.ui.close_parts();
        let ui = &mut self.ui;
        // The menu over everything (WP11.5a), with the real pointer.
        ui.set_frame_scale(ui_scale);
        menu_actions.extend(crate::menu_view::finish_frame(ui, real, menu));
        self.menu_actions = menu_actions;
    }

    /// The notices under the plate in the middle: the replay's line and verdict (WP13.2b), what is being
    /// built (WP6.2), and what a save or a load did (WP13.3a), one line each on a plate as wide as its
    /// text, one under the other. The height of a row, the most it is wide, the size of its text and the
    /// space between two are `hud.ron`.
    ///
    /// Returns where the plates stand. They keep to the left of the objectives while their text allows it.
    fn notice_strip(&mut self, stats: &HudStats, hud: &HudLayout) -> Vec<Rect> {
        let ui = &mut self.ui;
        let m = material();
        let sizes = PlateSizes::of(&hud.metrics.notice, hud.scale);
        let first = hud.notice;
        let mut plates = Vec::new();
        let panel = stats.objectives.as_ref().filter(|o| o.shown());
        let clear = panel.map(|_| crate::objectives::columns(hud).0 - sizes.gap);
        let mut y = first.y;
        // A line is shortened (with an ellipsis) to the most a plate is wide, never drawn over its edge.
        let mut say = |ui: &mut Ui, line: &str, px: f32, ink: Color, most: f32| {
            let look = crate::hud_mounts::PlateLook {
                ink,
                ..notice_plate(None)
            };
            let s = PlateSizes {
                text_px: px,
                row: sizes.row.max((px * 1.5).round()),
                ..sizes
            };
            let line = ui.shorten_in(FACE, line, px, most - s.beside(false));
            let w = (measure(ui, &line, px).0 + s.beside(false)).ceil();
            let mut x = (first.x + (first.w - w) * 0.5).round();
            let (lo, hi) = hud.notice_room;
            if w > first.w && w <= hi - lo {
                x = x.min(hi - w).max(lo);
            }
            if let Some(clear) = clear
                && w <= clear - lo
            {
                x = x.min(clear - w).max(lo).floor();
            }
            let screen = ui.screen();
            let x = x.min(screen.right() - w).max(0.0);
            let at = text_plate(ui, (x, y), &[line], look, &s);
            ui.block_rect(at);
            plates.push(at);
            y = at.bottom() + s.gap;
        };
        if let Some(replay) = &stats.replay {
            say(ui, &replay.line, sizes.text_px, m.ink.bone, first.w);
            if let Some(v) = &replay.verdict {
                // The plate is as wide as the sentence needs, and the sentence is made smaller when even the
                // whole window is too narrow for it.
                let px0 = f32::from(v.px) * hud.scale;
                let (text_w, _) = measure(ui, &v.text, px0);
                let screen_w = ui.screen().w;
                let pad = sizes.pad / hud.scale;
                let (px, _) = verdict_fit(text_w, px0, hud.scale, pad, 0.0, screen_w);
                let c = v.colour;
                say(ui, &v.text, px, Color(c.0, c.1, c.2, c.3), screen_w);
            }
        }
        // These grow with their text, over the plate's usual width when it needs more.
        let (lo, hi) = hud.notice_room;
        for line in [&stats.build_line, &stats.notice_line]
            .into_iter()
            .flatten()
        {
            say(ui, line, sizes.text_px, m.ink.bone, hi - lo);
        }
        plates
    }

    /// Where every block stands in a window of `window` physical pixels at DPI factor `scale_factor`;
    /// `deck`: the scene has a build deck. Without one, and with the HUD hidden (`--no-hud`), the whole
    /// window is the play rectangle.
    fn lay_out(&self, window: (u32, u32), scale_factor: f64, deck: bool) -> HudLayout {
        hud_layout::layout(
            Rect::new(0.0, 0.0, window.0 as f32, window.1 as f32),
            self.ui
                .config()
                .effective_scale(hud_scale_factor(window, scale_factor)),
            hud_layout::shipped_look(),
            self.edge_band,
            self.frame_mode,
            self.minimap.is_some(),
        )
        .with_deck(deck && !self.hidden)
    }

    /// Puts the camera's focus on `target` so that it lands in the middle of the part of the window the
    /// player plays in: the window less the deck's height, or all of it without a `deck`. The layout
    /// is made here for the window as it is now (`window` physical pixels, DPI factor
    /// `scale_factor`), so it holds before the first frame and right after a resize too. For a group
    /// recalled by a double tap and the mission's camera; not for `--focus` and not for a loaded
    /// game's saved camera, which stay exact.
    pub fn centre_camera(
        &self,
        camera: &mut Camera,
        target: DVec2,
        window: (u32, u32),
        scale_factor: f64,
        deck: bool,
    ) {
        let l = self.lay_out(window, scale_factor, deck);
        camera.set_focus(hud_layout::focus_for(camera, target, l.play, l.window));
    }

    /// The blocks of the last frame, `None` before the first.
    pub fn layout(&self) -> Option<&HudLayout> {
        self.layout.as_ref()
    }

    /// The tab the sidebar shows (WP11.1): the model of the next frame is built for it.
    pub fn sidebar_tab(&self) -> crate::sidebar::Tab {
        self.sidebar.tab
    }

    /// The sidebar's tab and scroll. A new scene starts from the default ([`Hud::reset_sidebar`]).
    pub fn sidebar_state(&self) -> crate::sidebar_view::SidebarState {
        self.sidebar
    }

    /// Shows `tab` at the top of its items, as a click on the tab would (the sidebar follows the
    /// selection to a factory's tab, WP6.9).
    pub fn show_sidebar_tab(&mut self, tab: crate::sidebar::Tab) {
        self.sidebar.tab = tab;
        self.sidebar.scroll = 0;
    }

    /// Puts the sidebar back on its default tab at scroll 0 (a Restart, a load or a new scene). Nothing of the old
    /// scene moves on: the first frame of the new one stands still, as the first one of the program does.
    pub fn reset_sidebar(&mut self) {
        self.sidebar = crate::sidebar_view::SidebarState::default();
        self.leader = None;
        self.objectives_folded = false;
        self.ui.set_motion(None);
    }

    /// The key that folds the objectives or opens them; it does nothing while there are none on the screen.
    pub fn objectives_key(&mut self, actions: &sf_engine::ActionState) {
        self.objectives_folded ^=
            self.objectives.at.is_some() && actions.pressed(sf_engine::Action::ToggleObjectives);
    }

    /// Folds the list, as its key does.
    #[cfg(test)]
    pub(crate) fn fold_objectives_for_test(&mut self) {
        self.objectives_folded = true;
    }

    /// Whether the list of objectives is folded to its head.
    pub fn objectives_folded(&self) -> bool {
        self.objectives_folded
    }

    /// The panel of the objectives in the last frame.
    pub fn objectives(&self) -> crate::objectives::Drawn {
        self.objectives
    }

    /// All that the last frame drew but the map with its beam: every quad, and the box of those that have one.
    #[cfg(test)]
    pub(crate) fn drawn_for_test(
        &self,
    ) -> Vec<(Vec<sf_ui::draw::Vertex>, Option<sf_ui::BoxParams>)> {
        use sf_ui::Texture;
        let list = self.ui.draw_list();
        let quads = list.vertices.chunks_exact(4);
        quads
            .filter(|q| q[0].texture() != Texture::Radar)
            .map(|q| {
                let boxed = matches!(q[0].texture(), Texture::Box | Texture::Sweep);
                let own = boxed.then(|| list.boxes[q[0].index()]);
                // The number of the box is not of the picture.
                let plain = q.iter().map(|v| sf_ui::draw::Vertex {
                    mode: [v.mode[0], 0, 0, 0],
                    ..*v
                });
                (plain.collect(), own)
            })
            .collect()
    }

    /// The minimap of `map` without a GPU, as [`Hud::attach`] leaves it (the selection slot stands beside it).
    #[cfg(test)]
    pub(crate) fn bake_minimap_for_test(&mut self, map: &Map) {
        self.minimap = Some(Minimap::new(map, crate::radar_look::shipped()));
    }

    /// Sets the sidebar's tab and scroll (the tests put it somewhere before a restart).
    #[cfg(test)]
    pub(crate) fn set_sidebar_state(&mut self, state: crate::sidebar_view::SidebarState) {
        self.sidebar = state;
    }

    /// What the sidebar's clicks of the last frame asked for; taken once.
    pub fn take_sidebar_actions(&mut self) -> Vec<crate::sidebar::Action> {
        std::mem::take(&mut self.sidebar_actions)
    }

    /// The control group whose cell was clicked in the last frame (`0` is the key 1); taken once.
    pub fn take_group_click(&mut self) -> Option<usize> {
        self.group_click.take()
    }

    /// The command button that was pressed in the last frame; taken once.
    pub fn take_command_click(&mut self) -> Option<crate::command_bar::CommandButton> {
        self.command_click.take()
    }

    /// A click on the sidebar, as the next frame's [`Hud::take_sidebar_actions`] returns it (tests of what a
    /// frame does with it).
    #[cfg(test)]
    pub(crate) fn push_sidebar_action_for_test(&mut self, action: crate::sidebar::Action) {
        self.sidebar_actions.push(action);
    }

    /// A click on a command button, as the next frame's [`Hud::take_command_click`] returns it.
    #[cfg(test)]
    pub(crate) fn push_command_click_for_test(
        &mut self,
        button: crate::command_bar::CommandButton,
    ) {
        self.command_click = Some(button);
    }

    /// Whether the UI took this frame's wheel movement.
    pub fn wheel_consumed(&self) -> bool {
        self.ui.wheel_consumed()
    }

    /// The scale of what is drawn over the field in the last frame (`ui.ron`'s scale and the player's
    /// setting times the window's scale factor): strategic icons and their click size follow it. The HUD
    /// itself also grows with the window's height ([`hud_scale_factor`]).
    pub fn scale(&self) -> f32 {
        self.world_scale
    }

    /// The cursor is over a UI panel, button or the minimap: the units
    /// behind it are not hovered.
    pub fn pointer_over_ui(&self) -> bool {
        self.ui.pointer_over_ui()
    }

    /// The middle button went down on the UI and is still held.
    pub fn middle_captured(&self) -> bool {
        self.ui.button_captured(MouseButton::Middle)
    }

    /// The layer for what the game draws over the scene but under the panels
    /// (selection rings, health bars, the drag rectangle). Valid after
    /// [`Hud::frame`], which clears it.
    pub fn world_layer(&mut self) -> sf_ui::Layer<'_> {
        self.ui.world_layer()
    }

    /// The panels of the frame ([`draw_panels`]) with the build pictures chosen by
    /// [`Hud::set_sidebar_pictures`]; keeps what the sidebar's clicks asked for.
    fn draw_panels(
        &mut self,
        input: &UiInput,
        stats: &HudStats,
        hud: &HudLayout,
        mission: Option<Rect>,
    ) {
        let pictures = self.active_pictures.and_then(|(faction, tint)| {
            let set = self.pictures.as_ref()?;
            Some(crate::sidebar_pictures::Pictures { set, faction, tint })
        });
        self.sidebar_actions =
            draw_panels(&mut self.ui, input, stats, &mut self.sidebar, pictures, hud);
        self.leader = match &stats.panel {
            Some(crate::selection_panel::Panel::Group(group)) => group.leader(self.leader),
            _ => None,
        };
        let shown = (pictures, self.leader);
        self.command_click = selection_slot(&mut self.ui, input, stats, hud, mission, shown);
    }

    /// Packs the cursor pictures of `dir` into the UI's atlas (WP3.5).
    pub fn load_cursors(&mut self, dir: &Path) -> Result<sf_ui::CursorSet, sf_ui::CursorError> {
        let set = sf_ui::CursorSet::load(dir, self.ui.atlas_mut());
        self.ui.keep_atlas();
        set
    }

    /// Draws cursor `index` of `set` with its hotspot at `at` (physical
    /// pixels) over everything, panels included. Valid after [`Hud::frame`],
    /// which clears the list; call it last, before [`Hud::draw`].
    pub fn draw_cursor(&mut self, set: &sf_ui::CursorSet, index: usize, at: (f32, f32)) {
        self.ui.draw_cursor(set, index, at);
    }

    /// The boxes of the last frame painted with `look` (tests and pictures).
    pub fn boxes_of(&self, look: &sf_ui::BoxLook) -> Vec<Rect> {
        self.ui.boxes_of(look)
    }

    /// The UI's draw calls in the last [`Hud::draw`] (WP11.17g: 1 whatever the HUD shows).
    pub fn ui_draw_calls(&self) -> u32 {
        self.gpu.as_ref().map_or(0, UiRenderer::draw_calls)
    }

    /// Texels of the UI atlas uploaded by the last [`Hud::draw`] (WP11.17g: the changed rectangles).
    pub fn ui_uploaded_texels(&self) -> u64 {
        self.gpu.as_ref().map_or(0, UiRenderer::uploaded_texels)
    }

    /// The UI's atlas (tests read its size and dump it).
    pub fn ui_atlas(&self) -> &sf_ui::Atlas {
        self.ui.atlas()
    }

    /// Glyphs the UI's atlas had no room for (should stay 0).
    pub fn ui_dropped_glyphs(&self) -> u32 {
        self.ui.dropped_glyphs()
    }

    /// [`Hud::draw`] into an image (a headless renderer; the screenshot tests).
    pub fn draw_to_image(
        &mut self,
        renderer: &mut Renderer,
    ) -> Result<sf_render::image::Rgba8, RenderError> {
        match &mut self.gpu {
            Some(gpu) => {
                let ui = &mut self.ui;
                renderer.render_to_image_with(|target| gpu.render(target, ui))
            }
            None => renderer.render_to_image_with(|_| {}),
        }
    }

    /// The UI on one colour, for a frame without a scene (WP11.11v).
    pub fn draw_over_fill(
        &mut self,
        renderer: &mut Renderer,
        fill: [u8; 3],
    ) -> Result<(), RenderError> {
        match &mut self.gpu {
            Some(gpu) => {
                let ui = &mut self.ui;
                renderer.render_fill_with(fill, |target| gpu.render(target, ui))
            }
            None => renderer.render_fill_with(fill, |_| {}),
        }
    }

    /// Render the scene and the UI on top.
    pub fn draw(&mut self, renderer: &mut Renderer) -> Result<(), RenderError> {
        match &mut self.gpu {
            Some(gpu) => {
                let ui = &mut self.ui;
                renderer.render_with(|target| gpu.render(target, ui))
            }
            None => renderer.render(),
        }
    }
}

/// The panels of a frame: the deck with the credits and the power or, without a deck (the crowd
/// scene), the credits alone in the same place. Returns what the deck's clicks asked for.
fn draw_panels(
    ui: &mut Ui,
    input: &UiInput,
    stats: &HudStats,
    sidebar: &mut crate::sidebar_view::SidebarState,
    pictures: Option<crate::sidebar_pictures::Pictures<'_>>,
    hud: &HudLayout,
) -> Vec<crate::sidebar::Action> {
    let mut actions = Vec::new();
    match &stats.sidebar {
        Some(model) => {
            let looks = crate::sidebar_view::Looks {
                look: crate::sidebar_view::shipped_look(),
                money: crate::money_view::shipped_look(),
            };
            actions =
                crate::sidebar_view::frame_in(ui, input, sidebar, model, looks, pictures, hud);
        }
        None => {
            if let Some(money) = &stats.money {
                let look = crate::money_view::shipped_look();
                let short = crate::money_view::is_short(look, money.credits, money.waiting);
                crate::hud_mounts::credits(ui, hud, money.credits, short);
            }
        }
    }
    actions
}

/// The scale factor the UI of a window is built with: the window's own, or more when the window is higher
/// than 1080 pixels ([`sf_data::hud_look::HudLook::scale_of_height`]), so the HUD keeps its share of the
/// screen.
fn hud_scale_factor(window: (u32, u32), scale_factor: f64) -> f64 {
    hud_layout::shipped_look().scale_of_height(window.1, scale_factor)
}

/// The selection slot (WP11.17i, until the selection panel of a later package): "N selected" or
/// "inspecting" over the production readout of the selected factory, on a plate as high as its rows,
/// at most [`HudLayout::selection_slot`], on the slot's lower edge and under `mission`, the box the
/// mission lines took. One selected factory has no header: its readout begins with its name. Not drawn
/// while nothing is selected and no factory shows its queue. The answer is the command button that was
/// pressed: as everywhere in the HUD a button acts when the pointer goes down on it, and one that is off
/// does not.
fn selection_slot(
    ui: &mut Ui,
    input: &UiInput,
    stats: &HudStats,
    hud: &HudLayout,
    mission: Option<Rect>,
    (pictures, leader): (
        Option<crate::sidebar_pictures::Pictures<'_>>,
        Option<sf_sim::Kind>,
    ),
) -> Option<crate::command_bar::CommandButton> {
    let slot = hud.selection_slot?;
    // The match is decided and the slot stands over the map (a small window): the buttons under the banner
    // need its place.
    if stats.result.is_some() && hud.minimap.is_some_and(|m| slot.x <= m.block.x) {
        return None;
    }
    let words = &hud_layout::shipped_look().words;
    let header = if stats.inspecting {
        Some(words.inspecting.clone())
    } else if stats.selected > 1 && !stats.production.is_empty() {
        // The readout is the first factory's of several things selected, and it says so.
        Some(words.first_of.replace("{n}", &stats.selected.to_string()))
    } else if stats.selected > 1 || (stats.selected == 1 && stats.production.is_empty()) {
        Some(format!("{} {}", stats.selected, words.selected))
    } else {
        None
    };
    if header.is_none() && stats.production.is_empty() {
        return None;
    }
    let gutter = f32::from(hud_layout::shipped_look().gutter_px) * hud.scale;
    let top = mission
        .filter(|m| m.x < slot.right() && slot.x < m.right())
        .map_or(slot.y, |m| slot.y.max((m.bottom() + gutter).ceil()));
    let look = crate::production_view::shipped_look();
    // The whole plate, in either form, comes in and goes as one part.
    let mark = ui.mark();
    let come = |ui: &mut Ui| {
        let slide = crate::hud_motion::shipped().selection;
        let down = f32::from(slide.px) * hud.scale;
        ui.part("selection", 0, mark, slide.glide, (0.0, down));
    };
    if let Some(panel) = &stats.panel {
        let area = Rect::new(slot.x, top, slot.w, (slot.bottom() - top).max(0.0));
        let d = crate::selection_panel_view::Draw {
            look,
            sizes: &hud.metrics.panel,
            deck: &hud.metrics.deck,
            scale: hud.scale,
            height: hud.deck.h,
            pictures,
            lines: &stats.production,
            selected_word: &words.selected,
            commands: stats.commands.as_ref(),
            cursor: input.cursor,
            leader,
        };
        if let Some(drawn) = crate::selection_panel_view::draw(ui, panel, area, &d) {
            // Another thing's content comes up where it stands.
            let glide = crate::hud_motion::shipped().content;
            let new = ui.changed(("content", 0), panel.face(), glide);
            if new < 1.0 {
                ui.carry(drawn.content, (0.0, 0.0), new);
            }
            come(ui);
            let items = stats.commands.iter().flat_map(|bar| &bar.items);
            let (item, button) = items
                .zip(drawn.commands)
                .find(|(_, at)| input.cursor.is_some_and(|(x, y)| at.contains(x, y)))?;
            let mark = ui.mark();
            crate::command_view::tooltip(ui, item, button, drawn.plate, hud.scale);
            crate::hud_motion::tooltip(ui, mark, hud.scale);
            let pressed = item.live && input.pressed(MouseButton::Left);
            return pressed.then_some(item.what);
        }
    }
    let rows = crate::production_view::rows(
        ui,
        header.as_deref(),
        &stats.production,
        look,
        (slot.w, slot.bottom() - top),
        hud.scale,
    )
    .rows;
    if rows.is_empty() {
        return None;
    }
    let h = crate::production_view::rows_height(rows.len(), look, hud.scale);
    let plate = Rect::new(slot.x, slot.bottom() - h, slot.w, h);
    ui.block_rect(plate);
    ui.painted(plate, &material().block, Cut::None);
    crate::production_view::draw_rows(ui, &rows, look, plate, hud.scale);
    come(ui);
    None
}

#[cfg(test)]
mod tests {
    mod motion;

    use super::*;
    use crate::fog_view::GhostBook;
    use crate::menu::Item;
    use crate::production_view::{Line, Part, Tone};
    use sf_render::CameraConfig;

    /// The verdict strip takes the width of its text, and a window too narrow for it makes the text smaller.
    #[test]
    fn the_verdict_strip_fits_its_text() {
        // Short text: the usual strip. Long text, wide window: the strip grows, the text keeps its size.
        assert_eq!(
            verdict_fit(300.0, 22.0, 1.0, 12.0, 520.0, 800.0),
            (22.0, 520.0)
        );
        assert_eq!(
            verdict_fit(1000.0, 22.0, 1.0, 12.0, 520.0, 1600.0),
            (22.0, 1024.0)
        );
        // Too narrow (room 764): the text goes from 22 to 16 pixels and the strip is its width and the padding.
        let (px, width) = verdict_fit(1000.0, 22.0, 1.0, 12.0, 520.0, 800.0);
        assert_eq!(px, 16.0);
        assert!((width - 751.27).abs() < 0.01, "{width}");
        // At UI scale 2 the padding and the edge count twice (room 1000 - 72 = 928).
        let (px, _) = verdict_fit(1000.0, 22.0, 2.0, 12.0, 520.0, 1000.0);
        assert_eq!(px, 20.0);
    }

    fn assets() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    }

    /// A HUD with a baked minimap (as `attach` leaves it, without a GPU).
    fn hud_with_minimap() -> Hud {
        let mut hud = Hud::new(&assets());
        let map = sf_data::map::generate::generate(64, 64, 1);
        hud.bake_minimap_for_test(&map);
        hud
    }

    /// One CPU frame of the game's HUD in a window of `size` at DPI factor `dpi`, the pointer at
    /// `cursor`, `down` pressing the left button; returns nothing, the HUD keeps the frame.
    fn run(hud: &mut Hud, size: (u32, u32), dpi: f64, input: UiInput, stats: HudStats) {
        let (views, table) = SimSnapshot::test_views(&[]);
        let snap = SimSnapshot::of_views(views, table);
        let mut camera = Camera::new(
            CameraConfig {
                map_size: DVec2::new(64.0, 64.0),
                ..CameraConfig::default()
            },
            size.0,
            size.1,
        );
        hud.frame_from(
            input,
            size,
            dpi,
            &mut camera,
            &snap,
            &GhostBook::new(),
            stats,
            None,
        );
    }

    /// The structures tab of a Meridian player with everything standing, as the HUD gets it.
    fn sidebar_stats() -> HudStats {
        let defs = sf_data::units::UnitDefs::embedded();
        let look = crate::sidebar_view::shipped_look();
        let catalog = crate::sidebar::Catalog::build(
            &defs,
            sf_data::units::Faction::Meridian,
            look,
            sf_sim::BuildSpeed::FULL,
        );
        let mut standing: Vec<sf_sim::Kind> = catalog.entries().iter().map(|e| e.kind).collect();
        standing.push(sf_sim::Kind(defs.kind_of("construction_center").unwrap()));
        standing.sort();
        let sit = crate::sidebar::Situation {
            standing,
            anchor: true,
            credits: Some(10_000),
            ..crate::sidebar::Situation::default()
        };
        let model = crate::sidebar::model(
            &catalog,
            &sit,
            crate::sidebar::Tab::Structures,
            None,
            None,
            look,
        );
        HudStats {
            sidebar: Some(model),
            ..HudStats::default()
        }
    }

    /// The pictures the last frame drew in `r`: each layer and its place.
    fn pictures_in(hud: &Hud, r: Rect) -> Vec<(u8, Rect, [u8; 4])> {
        quads_in(hud, r, sf_ui::Texture::Picture)
    }

    /// [`pictures_in`] for the quads that are drawn from `texture`.
    fn quads_in(hud: &Hud, r: Rect, texture: sf_ui::Texture) -> Vec<(u8, Rect, [u8; 4])> {
        hud.ui
            .draw_list()
            .vertices
            .chunks_exact(4)
            .filter(|q| q[0].texture() == texture)
            .map(|q| {
                let at = Rect::new(
                    q[0].pos[0],
                    q[0].pos[1],
                    q[2].pos[0] - q[0].pos[0],
                    q[2].pos[1] - q[0].pos[1],
                );
                (q[0].mode[1], at, q[0].color)
            })
            .filter(|(_, at, _)| r.contains(at.x, at.y))
            .collect()
    }

    /// The whole window of the last frame.
    fn window(hud: &Hud) -> Rect {
        hud.ui.screen()
    }

    /// Every block of the HUD has the line of the player's side along its top, and with the colour-blind set of
    /// player colours that of the other pair; the mounts and the top plate have none.
    #[test]
    fn the_blocks_wear_the_line_of_the_players_side() {
        use sf_data::units::Faction;
        let m = material();
        let safe = crate::palette::minimap_dots(crate::settings::PaletteChoice::ColourBlind);
        assert!(safe.is_some());
        for (dots, sides) in [(None, &m.sides), (safe, &m.sides_safe)] {
            for faction in [Faction::Meridian, Faction::Veyran] {
                let mut hud = hud_with_minimap();
                hud.side = Some(faction);
                hud.set_owner_dots(dots.clone());
                let input = UiInput::default();
                run(&mut hud, (1920, 1080), 1.0, input, sidebar_stats());
                let want = u32::from_le_bytes(sides.of(faction).to_array());
                let boxes = &hud.ui.draw_list().boxes;
                let blocks: Vec<_> = boxes.iter().filter(|b| b.is(&m.block)).collect();
                assert!(blocks.len() >= 2, "{}", blocks.len());
                for b in blocks {
                    assert!(b.shape[1] >= 1.0 && b.c_under[1] == want, "{faction:?}");
                }
                let lined = boxes.iter().filter(|b| b.shape[1] > 0.0);
                assert!(lined.into_iter().all(|b| b.is(&m.block)));
            }
        }
    }

    /// WP11.17g: the game's UI atlas is 1024 x 1024 from the start, with the minimap's slot taken
    /// before anything else, so it does not grow in a match.
    #[test]
    fn the_game_ui_reserves_1024_square() {
        assert_eq!(ATLAS_ROWS, 1024);
        let hud = Hud::new(&assets());
        let atlas = hud.ui.atlas();
        assert_eq!((atlas.width(), atlas.height()), (1024, 1024));
        let slot = hud.ui.minimap_slot().expect("the minimap's slot is taken");
        assert_eq!(
            (slot.w, slot.h),
            (sf_ui::MOST_SIDE + 2, sf_ui::MOST_SIDE + 2)
        );
    }

    /// WP11.17h fix round: the pictures the runner chooses with `set_sidebar_pictures` reach the
    /// deck the HUD draws: one picture for each shown item, inside its tile, in the player's tint; none
    /// before they are chosen. They follow the faction without another read.
    #[test]
    fn the_hud_draws_the_pictures_it_was_given() {
        use sf_data::units::Faction;
        let stats = sidebar_stats();
        let kinds: Vec<_> = {
            let items = &stats.sidebar.as_ref().unwrap().items;
            items.iter().take(10).map(|i| i.kind).collect()
        };
        assert!(kinds.len() >= 8, "the structures tab has {}", kinds.len());
        let mut hud = Hud::new(&assets());
        run(
            &mut hud,
            (1280, 720),
            1.0,
            UiInput::default(),
            stats.clone(),
        );
        assert!(pictures_in(&hud, window(&hud)).is_empty());
        let tint = Color(134, 52, 44, 255);
        let mut seen = Vec::new();
        for faction in [Faction::Meridian, Faction::Veyran] {
            assert_eq!(hud.set_sidebar_pictures_from(assets, faction, tint), None);
            run(
                &mut hud,
                (1280, 720),
                1.0,
                UiInput::default(),
                stats.clone(),
            );
            let l = crate::sidebar_layout::layout_in(hud.layout().unwrap());
            let drawn = pictures_in(&hud, l.deck);
            assert_eq!(drawn.len(), kinds.len());
            let set = hud.sidebar_pictures().unwrap().set;
            for (n, (layer, at, color)) in drawn.iter().enumerate() {
                assert_eq!(Some(*layer), set.layer(faction, kinds[n]), "item {n}");
                assert_eq!(*at, l.slot(n).inset(1.0), "item {n}");
                assert_eq!(*color, tint.to_array());
            }
            seen.push(drawn[0].0);
        }
        assert_ne!(seen[0], seen[1], "each faction has its own power plant");
        // Chosen again, the files are not asked for.
        let again = hud.set_sidebar_pictures_from(|| panic!("read"), Faction::Meridian, tint);
        assert_eq!(again, None);
    }

    /// A faction whose pictures cannot be read (a wrong asset root) keeps the coloured tiles, and
    /// the failure is reported once, not every frame; the root is not looked for again.
    #[test]
    fn a_wrong_asset_root_keeps_the_tiles_and_reports_once() {
        let stats = sidebar_stats();
        let mut hud = Hud::new(&assets());
        let bad = || std::env::temp_dir().join("sf_game_no_assets_here");
        let tint = Color(191, 47, 47, 255);
        let faction = sf_data::units::Faction::Meridian;
        let first = hud.set_sidebar_pictures_from(bad, faction, tint);
        assert!(
            first.is_some_and(|e| e.contains("240x176")),
            "the master file is named"
        );
        let again =
            hud.set_sidebar_pictures_from(|| panic!("the root is asked for again"), faction, tint);
        assert_eq!(again, None);
        assert!(hud.sidebar_pictures().is_none());
        run(&mut hud, (1280, 720), 1.0, UiInput::default(), stats);
        assert!(pictures_in(&hud, window(&hud)).is_empty());
    }

    /// D2 of the first review of WP11.17i: UI scales 1 to 2 and back at 1080p, 1440p and 4K always have the
    /// pictures, no glyph is dropped, the atlas stays as large as it began, and the pictures' array is not
    /// written again (the graphics card scales it).
    #[test]
    fn a_sweep_of_ui_scales_and_windows_keeps_the_pictures() {
        let stats = sidebar_stats();
        let faction = sf_data::units::Faction::Veyran;
        let mut hud = hud_with_minimap();
        let tint = Color(134, 52, 44, 255);
        assert_eq!(hud.set_sidebar_pictures_from(assets, faction, tint), None);
        let revision = hud.ui.pictures().revision();
        for (size, dpi) in [
            ((1920, 1080), 1.0),
            ((2560, 1440), 1.0),
            ((3840, 2160), 2.0),
        ] {
            for scale in [1.0f32, 1.25, 1.5, 2.0, 1.5, 1.25, 1.0] {
                hud.set_user_scale(scale);
                run(&mut hud, size, dpi, UiInput::default(), stats.clone());
                let what = format!("{size:?} dpi {dpi} scale {scale}");
                assert!(!pictures_in(&hud, window(&hud)).is_empty(), "{what}");
                assert_eq!(hud.ui.dropped_glyphs(), 0, "{what}");
                assert_eq!(hud.ui.atlas().height(), ATLAS_ROWS, "{what}");
            }
        }
        assert_eq!(hud.ui.pictures().revision(), revision);
    }

    /// The signs, the map and its marks find room after every window and scale a player can go through: a sign
    /// without room is not drawn and nobody hears of it.
    #[test]
    fn the_atlas_has_room_after_many_windows_and_scales() {
        let mut hud = hud_with_minimap();
        let mut most = 0;
        for round in 0..2 {
            #[rustfmt::skip]
            let sizes = [
                (1280, 720), (1366, 768), (1440, 900), (1600, 900), (1680, 1050), (1920, 1080),
                (1920, 1200), (2560, 1080), (2560, 1440), (3440, 1440), (3840, 2160),
            ];
            for (w, h) in sizes {
                for scale in [1.0f32, 1.25, 1.5, 2.0] {
                    hud.set_user_scale(scale);
                    run(&mut hud, (w, h), 1.0, UiInput::default(), full_stats());
                    let what = format!("round {round}, {w} x {h}, scale {scale}");
                    assert_eq!(hud.ui.dropped_glyphs(), 0, "{what}");
                    assert_eq!(hud.ui.dropped_signs(), 0, "{what}");
                    most = most.max(hud.ui.atlas().used_rows());
                }
            }
        }
        // A window dragged from small to large: one scale after another.
        for h in (720..2160).step_by(16) {
            run(
                &mut hud,
                (h * 16 / 9, h),
                1.0,
                UiInput::default(),
                full_stats(),
            );
            assert_eq!(
                (hud.ui.dropped_glyphs(), hud.ui.dropped_signs()),
                (0, 0),
                "{h}"
            );
            most = most.max(hud.ui.atlas().used_rows());
        }
        println!(
            "most rows of the atlas in use: {most} of {}",
            hud.ui.atlas().height()
        );
        // The credits and the headings are glyphs now (before: lamp figures and sentence case), so this
        // sweep over many windows and scales needs more than the 1024 rows at its peak (measured on CI: 1630
        // of 2048). The atlas may grow once, to 2048 rows; no glyph or sign is dropped.
        let height = hud.ui.atlas().height();
        assert!(
            height == ATLAS_ROWS || (most > ATLAS_ROWS && height <= 2 * ATLAS_ROWS),
            "its texture is made once, or grows once: {height}, most {most}"
        );
    }

    /// The HUD's own scale (WP11.17m-1): it grows with the window's height, so 2560 x 1440 shows what
    /// 1920 x 1080 shows, only sharper; the icons over the field keep the window's factor.
    #[test]
    fn the_hud_keeps_its_share_of_a_higher_window() {
        let share = |size: (u32, u32), dpi: f64| {
            let mut hud = hud_with_minimap();
            run(&mut hud, size, dpi, UiInput::default(), sidebar_stats());
            let l = hud.layout().unwrap();
            (l.deck.h / size.1 as f32, l.scale, hud.scale())
        };
        let (full, scale, icons) = share((1920, 1080), 1.0);
        assert_eq!((scale, icons), (1.0, 1.0));
        let (big, scale, icons) = share((2560, 1440), 1.0);
        assert!((big - full).abs() < 0.002, "{big} {full}");
        assert!((scale - 1440.0 / 1080.0).abs() < 0.001 && icons == 1.0);
        // A window factor that asks for more is kept; a lower window does not shrink it.
        assert_eq!(share((2560, 1440), 1.5).1, 1.5);
        assert_eq!(share((1280, 720), 1.0).1, 1.0);
    }

    /// S2 and S3 of the first review: a camera move before the first frame, and right after a resize,
    /// lands in the middle of the play rectangle of the window as it is; without a deck that is the
    /// middle of the window.
    #[test]
    fn a_camera_move_is_centred_for_the_window_as_it_is_now() {
        let target = DVec2::new(130.0, 120.0);
        let camera = |size: (u32, u32)| {
            Camera::new(
                CameraConfig {
                    map_size: DVec2::new(256.0, 256.0),
                    ..CameraConfig::default()
                },
                size.0,
                size.1,
            )
        };
        let lands = |hud: &Hud, size: (u32, u32), deck: bool, play_h: f64| {
            let mut cam = camera(size);
            hud.centre_camera(&mut cam, target, size, 1.0, deck);
            let at = DVec2::new(f64::from(size.0) * 0.5, play_h * 0.5);
            let got = cam.ground_point(at).unwrap();
            assert!((got - target).length() < 1.0e-6, "{size:?} {deck}: {got:?}");
        };
        let mut hud = hud_with_minimap();
        assert!(hud.layout().is_none(), "no frame yet");
        // 1080 less the full deck and its margin, 720 less the compact one.
        lands(&hud, (1920, 1080), true, 848.0);
        run(
            &mut hud,
            (1920, 1080),
            1.0,
            UiInput::default(),
            sidebar_stats(),
        );
        lands(&hud, (1280, 720), true, 548.0);
        lands(&hud, (1280, 720), false, 720.0);
    }

    /// S3 of the first review: the play rectangle leaves out the deck only when the frame draws one
    /// (a match), not in the crowd scene or a replay, which have none.
    #[test]
    fn the_play_rectangle_is_the_whole_window_without_a_deck() {
        let mut hud = hud_with_minimap();
        let window = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        run(
            &mut hud,
            (1920, 1080),
            1.0,
            UiInput::default(),
            HudStats::default(),
        );
        assert_eq!(hud.layout().unwrap().play, window);
        run(
            &mut hud,
            (1920, 1080),
            1.0,
            UiInput::default(),
            sidebar_stats(),
        );
        assert_eq!(
            hud.layout().unwrap().play,
            Rect::new(0.0, 0.0, 1920.0, 848.0)
        );
    }

    /// L2 of the first review: the plate of the selection slot is as high as its lines, on the slot's
    /// lower edge, and a line too wide for a narrow slot goes on in a second row.
    #[test]
    fn the_selection_slot_is_as_high_as_its_lines_and_wraps_a_long_one() {
        let mut hud = hud_with_minimap();
        hud.ui.record_texts();
        let units = HudStats {
            selected: 5,
            ..HudStats::default()
        };
        run(&mut hud, (1920, 1080), 1.0, UiInput::default(), units);
        let slot = hud.layout().unwrap().selection_slot.unwrap();
        // One row of 22 and 5 above and below.
        let x = slot.center().0;
        assert!(hud.ui.blocks_pointer_at(x, slot.bottom() - 31.0));
        assert!(!hud.ui.blocks_pointer_at(x, slot.bottom() - 33.0));
        let waiting = HudStats {
            selected: 1,
            production: vec![Line::new(
                Part::Status,
                "Vehicle factory: waiting for credits to build the next one of the queue",
                Tone::Warn,
            )],
            ..HudStats::default()
        };
        run(&mut hud, (1280, 720), 1.0, UiInput::default(), waiting);
        let slot = hud.layout().unwrap().selection_slot.unwrap();
        let rows = texts_in(&hud, slot);
        let words: Vec<&str> = rows.iter().map(|(t, _)| t.as_str()).collect();
        // No "1 selected" over it: the readout begins with the factory's name.
        assert_eq!(
            words.join(" "),
            "Vehicle factory: waiting for credits to build the next one of the queue"
        );
        assert_eq!(words.len(), 2);
        assert!(rows.iter().all(|(_, b)| b.right() <= slot.right()));
    }

    /// The texts that begin in `r`.
    fn texts_in(hud: &Hud, r: Rect) -> Vec<(String, Rect)> {
        hud.ui
            .texts()
            .filter(|(_, b)| r.contains(b.x, b.y))
            .map(|(t, b)| (t.to_owned(), b))
            .collect()
    }

    /// The shipped definitions' Meridian catalog.
    fn catalog() -> crate::sidebar::Catalog {
        crate::sidebar::Catalog::build(
            &sf_data::units::UnitDefs::embedded(),
            sf_data::units::Faction::Meridian,
            crate::sidebar_view::shipped_look(),
            sf_sim::BuildSpeed::FULL,
        )
    }

    /// M1 of the second review: whatever is queued, at every supported size every item of the queue, the
    /// rally cell and the unit on offer are on the screen, or a row says how many are not. On the drawn
    /// texts, with the longest unit names of the game, all inside the slot and none over another.
    #[test]
    fn a_full_queue_loses_nothing_without_a_word() {
        let catalog = catalog();
        let mut units: Vec<(sf_sim::Kind, String)> = catalog
            .entries()
            .iter()
            .filter(|e| !catalog.is_structure(e.kind))
            .map(|e| (e.kind, e.name.clone()))
            .collect();
        units.sort_by_key(|(_, name)| std::cmp::Reverse(name.len()));
        let name = |k: sf_sim::Kind| catalog.name_of(k);
        // The number of items a queue text stands for.
        let stands_for = |text: &str| -> usize {
            if let Some(n) = text.strip_prefix('+') {
                return n.strip_suffix(" more").unwrap().parse().unwrap();
            }
            let Some((at, rest)) = text.split_once(". ") else {
                return 0;
            };
            match at.split_once('-') {
                Some(_) => rest.split_once('x').unwrap().0.parse().unwrap(),
                None => usize::from(at.parse::<usize>().is_ok()),
            }
        };
        for (size, scale) in [
            ((1280, 720), 1.0),
            ((1536, 864), 1.0),
            ((1920, 1080), 1.0),
            ((1280, 720), 2.0),
            ((1536, 864), 2.0),
            ((1920, 1080), 2.0),
            ((800, 600), 1.0),
        ] {
            for queued in 0..=5usize {
                for equal in [false, true] {
                    for (selected, mission) in [(1, false), (1, true), (3, true)] {
                        let what = format!(
                            "{size:?} x{scale}, {queued} (equal {equal}), {selected}, mission {mission}"
                        );
                        let queue: Vec<_> = (0..queued)
                            .map(|i| sf_sim::QueueItem {
                                kind: units[if equal { 0 } else { i }].0,
                                free: false,
                            })
                            .collect();
                        let view = sf_sim::FactoryView {
                            front_permille: if queued > 0 { 950 } else { 0 },
                            front_ticks: if queued > 0 { 300 } else { 0 },
                            front_paid: if queued > 0 { 1_330 } else { 0 },
                            status: if queued > 0 {
                                sf_sim::FactoryStatus::WaitingForMoney
                            } else {
                                sf_sim::FactoryStatus::Idle
                            },
                            queue,
                            rally: Some(sf_sim::Cell::new(127, 127)),
                            repeat: false,
                        };
                        let next = Some((units[0].1.as_str(), 1_400, 300));
                        let stats = HudStats {
                            selected,
                            production: crate::production_view::panel_lines(
                                "vehicle factory",
                                Some(&view),
                                next,
                                &name,
                            ),
                            mission_lines: if mission {
                                vec![
                                    "Hold the bridge until help is there".to_owned(),
                                    "Destroy the radar".to_owned(),
                                ]
                            } else {
                                Vec::new()
                            },
                            ..sidebar_stats()
                        };
                        let mut hud = hud_with_minimap();
                        hud.ui.record_texts();
                        hud.set_user_scale(scale);
                        run(&mut hud, size, 1.0, UiInput::default(), stats);
                        let slot = hud.layout().unwrap().selection_slot.unwrap();
                        // The mission lines are drawn first; over the minimap the slot begins under them.
                        let (above, texts): (Vec<_>, Vec<_>) = {
                            let mut all = texts_in(&hud, slot);
                            let starts = |t: &str| {
                                t.contains("3 selected") || t.to_lowercase().contains("vehicle")
                            };
                            let at = all
                                .iter()
                                .position(|(t, _)| starts(t))
                                .unwrap_or_else(|| panic!("{what}: {all:?}"));
                            let rest = all.split_off(at);
                            (all, rest)
                        };
                        let words: Vec<&str> = texts.iter().map(|(t, _)| t.as_str()).collect();
                        let all = words.join("|").to_lowercase();
                        // The reason comes first and the name gives way (F2): "waiting: credits - vehicle...".
                        assert!(all.contains("vehicle"), "{what}: {all}");
                        // Only at UI scale 2, under long mission lines, is there no room
                        // for the rally cell and the next unit; the last row counts them too.
                        let gone = usize::from(!all.contains("rally point set"))
                            + usize::from(!all.contains("next: "));
                        let small = scale == 2.0 && mission;
                        assert!(gone == 0 || small, "{what}: {all}");
                        assert_eq!(
                            words.iter().map(|t| stands_for(t)).sum::<usize>(),
                            queued + gone,
                            "{what}: {all}"
                        );
                        assert!(
                            all.contains("95%") || queued == 0 || gone > 0,
                            "{what}: {all}"
                        );
                        assert_eq!(
                            all.contains("first of 3 selected"),
                            selected == 3,
                            "{what}: {all}"
                        );
                        if size != (1280, 720) && size != (800, 600) && scale == 1.0 {
                            assert!(!all.contains(" more"), "{what}: {all}");
                        }
                        for (i, (text, a)) in texts.iter().enumerate() {
                            assert!(
                                a.right() <= slot.right() && a.bottom() <= slot.bottom(),
                                "{what}: {text} at {a:?} leaves {slot:?}"
                            );
                            for (other, b) in texts[i + 1..].iter().chain(&above) {
                                let meet = a.x < b.right()
                                    && b.x < a.right()
                                    && a.y < b.bottom()
                                    && b.y < a.bottom();
                                assert!(!meet, "{what}: {text} meets {other}");
                            }
                        }
                        // Under the mission lines, which stand above the slot when it is over the minimap.
                        for (text, m) in hud.ui.texts() {
                            if text.starts_with("Destroy") {
                                assert!(texts.iter().all(|(_, t)| t.y >= m.bottom()), "{what}");
                            }
                        }
                    }
                }
            }
        }
    }

    /// S1 of the second review: the longest lines the notice strip gets stand in it whole at the two
    /// reference sizes of the compact set and at 1080p: the replay's line, the repair and sale hints
    /// and every refusal of every structure.
    #[test]
    fn the_notice_strip_shows_its_longest_lines_whole() {
        let catalog = catalog();
        let structures: Vec<String> = catalog
            .entries()
            .iter()
            .filter(|e| catalog.is_structure(e.kind))
            .map(|e| e.name.clone())
            .collect();
        let look = &crate::menu_look::MenuLook::embedded().replay;
        let replay = |line: &str, speed: &str| {
            [
                ("{speed}", speed),
                ("{measured}", "19.9x"),
                ("{at}", "112:40"),
                ("{total}", "130:00"),
                ("{tick}", "135200"),
                ("{view}", "view: whole map"),
            ]
            .iter()
            .fold(line.to_owned(), |l, (from, to)| l.replace(from, to))
        };
        let repair = crate::repair_view::shipped_look();
        let mut lines = vec![
            replay(&look.line, "max"),
            replay(&look.line_held, "max"),
            replay(&look.line_jumping, "max"),
            replay(&look.line_ended, "max"),
            repair.hint_repair.clone(),
            repair.hint_sell.clone(),
        ];
        use sf_sim::PlacementError as E;
        for error in [
            E::BadTerrain,
            E::Occupied,
            E::UnitInTheWay,
            E::TooFarFromBase,
            E::ExitBlocked,
            E::EntityLimit,
        ] {
            let words = crate::placement_view::describe(error, &|_| String::new());
            lines.extend(
                structures
                    .iter()
                    .map(|name| format!("Build {name}: refused, {words}")),
            );
        }
        for size in [(1280, 720), (1536, 864), (1920, 1080)] {
            for line in &lines {
                assert!(!line.contains('{'), "{line}");
                let stats = HudStats {
                    build_line: Some(line.clone()),
                    replay: Some(ReplayHud {
                        line: line.clone(),
                        verdict: None,
                    }),
                    ..sidebar_stats()
                };
                let mut hud = hud_with_minimap();
                hud.ui.record_texts();
                run(&mut hud, size, 1.0, UiInput::default(), stats);
                let whole = hud.ui.texts().filter(|(t, _)| t == line).count();
                assert_eq!(whole, 2, "{size:?}: {line}");
            }
        }
    }

    /// S2 of the second review: at 1280 x 720 with UI scale 2 the banner of a decided match and its
    /// buttons are as large as the rest of the HUD, stand clear of every block, and a press on one
    /// reaches that button and nothing else.
    #[test]
    fn the_result_buttons_stand_clear_of_every_block() {
        for (size, scale) in [
            ((1280, 720), 2.0),
            ((1280, 720), 1.0),
            ((1920, 1080), 2.0),
            ((800, 600), 1.0),
        ] {
            let stats = || HudStats {
                selected: 1,
                production: crate::production_view::panel_lines(
                    "vehicle factory",
                    None,
                    Some(("light tank", 700, 200)),
                    &|_| String::new(),
                ),
                notice_line: Some("Game saved".to_owned()),
                result: Some(sf_sim::MatchResult {
                    tick: sf_sim::Tick(100),
                    verdict: sf_sim::Verdict::Won(crate::commands::LOCAL_PLAYER),
                }),
                ..sidebar_stats()
            };
            let mut hud = hud_with_minimap();
            hud.ui.record_texts();
            hud.set_user_scale(scale);
            run(&mut hud, size, 1.0, UiInput::default(), stats());
            let l = hud.layout().unwrap().clone();
            let menu = crate::menu_look::MenuLook::embedded();
            let r = &menu.result_buttons;
            let mut asked = Vec::new();
            for word in [&menu.words.restart, &menu.words.main_menu] {
                let label = hud
                    .ui
                    .texts()
                    .find(|(t, _)| *t == word.to_uppercase())
                    .unwrap()
                    .1;
                let (x, y) = label.center();
                let (w, h) = (f32::from(r.width_px), f32::from(r.height_px));
                let (w, h) = (w * l.scale, h * l.scale);
                let button = Rect::new(x - w * 0.5, y - h * 0.5, w, h);
                let what = format!("{word} at {size:?} x{scale}: {button:?}");
                assert!(hud.ui.blocks_pointer_at(button.x + 2.0, y), "{what}");
                assert!(!hud.ui.blocks_pointer_at(button.x - 3.0, y), "{what}");
                let blocks = [
                    Some(l.deck),
                    Some(l.credits),
                    Some(l.centre),
                    Some(l.notice),
                    // Over the map it is not drawn any more (a press beside a button would tell).
                    l.selection_slot
                        .filter(|s| s.x > l.minimap.unwrap().block.x),
                ];
                for b in blocks
                    .into_iter()
                    .flatten()
                    .chain(l.minimap.map(|m| m.block))
                    .chain(l.minimap.map(|m| m.groups))
                {
                    let clear = button.right() <= b.x
                        || b.right() <= button.x
                        || button.bottom() <= b.y
                        || b.bottom() <= button.y;
                    assert!(clear, "{what} meets {b:?}");
                }
                let mut input = UiInput {
                    cursor: Some((x, y)),
                    ..UiInput::default()
                };
                input.pressed[0] = true;
                input.down[0] = true;
                run(&mut hud, size, 1.0, input, stats());
                let mut actions = hud.take_menu_actions();
                assert!(hud.take_sidebar_actions().is_empty(), "{what}");
                input.pressed[0] = false;
                input.down[0] = false;
                input.released[0] = true;
                run(&mut hud, size, 1.0, input, stats());
                actions.extend(hud.take_menu_actions());
                assert!(hud.take_sidebar_actions().is_empty(), "{what}");
                assert_eq!(actions.len(), 1, "{what}");
                asked.extend(actions);
            }
            assert_eq!(asked, [Item::Restart, Item::MainMenu]);
            // The strategic icons keep the scale of the settings.
            assert_eq!(hud.scale(), scale);
        }
    }

    /// WP11.17m-1: the map, the selection and the deck are plates of one height on one line, the map in a
    /// well that fills its block, with no strip and no title over it.
    #[test]
    fn the_blocks_are_plates_of_one_height() {
        for (size, high) in [((1280, 720), 164.0), ((1920, 1080), 220.0)] {
            let (mut hud, stats) = hud_and_stats_of("rifleman");
            hud.ui.record_texts();
            run(&mut hud, size, 1.0, UiInput::default(), stats);
            let l = hud.layout().unwrap().clone();
            let map = l.minimap.unwrap();
            let plates = hud.ui.boxes_of(&material().block);
            assert_eq!(plates.len(), 3, "{plates:?}");
            assert!(plates.contains(&map.block) && plates.contains(&l.deck));
            for p in &plates {
                assert_eq!((p.h, p.bottom()), (high, l.deck.bottom()));
            }
            let wells = hud.ui.boxes_of(&material().well);
            assert!(wells.contains(&map.map));
            // The map takes all its block's height but the edge; the gauge has the rest of the width.
            assert_eq!(map.map.w, map.map.h);
            assert!(map.map.h > 0.9 * map.block.h);
            let over: Vec<_> = texts_in(&hud, map.map);
            assert_eq!(over.len(), 0, "the toggle is a sign: {over:?}");
        }
    }

    /// The merge of 7460c3b drew the production readout twice (text drawn over itself): the panels of
    /// a frame lay it out exactly once, in the selection slot.
    #[test]
    fn the_production_readout_is_drawn_once_per_frame() {
        let stats = HudStats {
            production: vec![
                Line::new(Part::Status, "barracks: rifleman 40%", Tone::Plain),
                Line::new(Part::Foot, "vehicle factory: idle", Tone::Accent),
            ],
            ..HudStats::default()
        };
        let mut hud = hud_with_minimap();
        run(
            &mut hud,
            (1920, 1080),
            1.0,
            UiInput::default(),
            stats.clone(),
        );
        let slot = hud.layout().unwrap().selection_slot.expect("a slot");
        let boxes: Vec<Rect> = hud.ui.text_boxes().to_vec();
        // Two lines, no header (nothing selected): two text boxes, both inside the slot.
        let in_slot: Vec<_> = boxes
            .iter()
            .filter(|b| {
                b.x >= slot.x
                    && b.right() <= slot.right()
                    && b.y >= slot.y
                    && b.bottom() <= slot.bottom()
            })
            .collect();
        assert_eq!(in_slot.len(), 2, "{boxes:?} in {slot:?}");
        // Nothing to show: no slot is drawn.
        run(
            &mut hud,
            (1920, 1080),
            1.0,
            UiInput::default(),
            HudStats::default(),
        );
        assert!(!hud.ui.blocks_pointer_at(slot.x + 1.0, slot.y + 1.0));
    }

    /// The slot says how many are selected, or that an enemy is inspected, in the words of `hud.ron`.
    #[test]
    fn the_selection_slot_has_a_header() {
        for (stats, want) in [
            (
                HudStats {
                    selected: 3,
                    ..HudStats::default()
                },
                "3 selected",
            ),
            (
                HudStats {
                    inspecting: true,
                    ..HudStats::default()
                },
                "inspecting",
            ),
        ] {
            let mut hud = hud_with_minimap();
            hud.ui.record_texts();
            run(&mut hud, (1920, 1080), 1.0, UiInput::default(), stats);
            let slot = hud.layout().unwrap().selection_slot.unwrap();
            assert!(hud.ui.blocks_pointer_at(slot.x + 1.0, slot.bottom() - 2.0));
            let said: Vec<String> = hud
                .ui
                .texts()
                .filter(|(_, b)| slot.contains(b.x, b.y) && slot.contains(b.right(), b.bottom()))
                .map(|(t, _)| t.to_lowercase())
                .collect();
            assert_eq!(said, [want]);
        }
    }

    /// WP11.17i: the player's HUD shows no developer numbers: a frame with every block filled says
    /// nothing of frames per second, ticks or a unit count (the F1 panel has them).
    #[test]
    fn the_player_hud_shows_no_developer_numbers() {
        let name = |_: sf_sim::Kind| "rifleman".to_owned();
        let stats = HudStats {
            selected: 3,
            build_line: Some("Power plant: choose a place".to_owned()),
            notice_line: Some("Game saved".to_owned()),
            production: crate::production_view::panel_lines(
                "Barracks",
                None,
                Some(("rifleman", 100, 60)),
                &name,
            ),
            mission_lines: vec!["Hold the bridge".to_owned()],
            ..sidebar_stats()
        };
        let mut hud = hud_with_minimap();
        hud.ui.record_texts();
        let on_tile = UiInput {
            cursor: Some((1450.0, 940.0)),
            ..UiInput::default()
        };
        run(&mut hud, (1920, 1080), 1.0, on_tile, stats);
        let said: Vec<String> = hud.ui.texts().map(|(t, _)| t.to_lowercase()).collect();
        // The frame is full: the deck, the slot, the strip, the tooltip and the minimap all speak.
        for word in ["first of 3 selected", "game saved", "structures"] {
            assert!(said.iter().any(|t| t == word), "{word}: {said:?}");
        }
        assert!(said.iter().any(|t| t.starts_with("time: ")), "the tooltip");
        for text in &said {
            for word in ["fps", "tick", "units", "entities"] {
                assert!(!text.contains(word), "{word}: {text}");
            }
        }
    }

    /// Every block takes the pointer where it is drawn, and nothing beside it does: the open middle,
    /// both side flanks and the four edge bands are the game's (a click there starts a selection or
    /// scrolls the camera).
    #[test]
    fn a_click_is_the_uis_on_a_block_and_the_games_beside_it() {
        let stats = HudStats {
            selected: 2,
            groups: Some(crate::hud_mounts::GroupCells::default()),
            clock: Some("12:47".to_owned()),
            ..sidebar_stats()
        };
        for (size, dpi) in [
            ((1920, 1080), 1.0),
            ((1280, 720), 1.0),
            ((2560, 1440), 1.0),
            ((3440, 1440), 1.0),
            ((1920, 1080), 1.5),
        ] {
            let mut hud = hud_with_minimap();
            run(&mut hud, size, dpi, UiInput::default(), stats.clone());
            let l = hud.layout().unwrap().clone();
            let blocked = |hud: &Hud, x: f32, y: f32| hud.ui.blocks_pointer_at(x, y);
            let mm = l.minimap.unwrap();
            let mut on = vec![l.deck, l.credits, mm.block, mm.groups];
            // The slot's plate is as high as its one line ("2 selected").
            let look = crate::production_view::shipped_look();
            let h = crate::production_view::rows_height(1, look, l.scale);
            on.extend(
                l.selection_slot
                    .map(|s| Rect::new(s.x, s.bottom() - h, s.w, h)),
            );
            for r in &on {
                for (x, y) in [r.center(), (r.x, r.y), (r.right() - 1.0, r.bottom() - 1.0)] {
                    assert!(blocked(&hud, x, y), "{size:?} {dpi}: ({x}, {y}) in {r:?}");
                }
                // One pixel beside the block is not blocked, unless another block is there.
                for (x, y) in [
                    (r.x - 1.0, r.center().1),
                    (r.right(), r.center().1),
                    (r.center().0, r.y - 1.0),
                    (r.center().0, r.bottom()),
                ] {
                    if !on.iter().any(|o| o.contains(x, y)) {
                        assert!(
                            !blocked(&hud, x, y),
                            "{size:?} {dpi}: ({x}, {y}) beside {r:?}"
                        );
                    }
                }
            }
            // The open middle, the flanks and the edge bands.
            let (w, h) = (size.0 as f32, size.1 as f32);
            let slot_right = l.selection_slot.map_or(mm.block.right(), |s| s.right());
            let mid = (slot_right + l.deck.x) * 0.5;
            for (x, y) in [
                (mid, h - 40.0),
                (mid, h * 0.5),
                (2.0, h * 0.5),
                (w - 3.0, h * 0.5),
                (w * 0.5, 2.0),
                (w * 0.5, h - 2.0),
                (w - 1.0, l.deck.y + 4.0),
                (l.deck.x + 4.0, h - 1.0),
                (1.0, mm.block.y + 4.0),
                (mm.block.x + 4.0, h - 1.0),
                (w - 1.0, 1.0),
            ] {
                assert!(
                    !blocked(&hud, x, y),
                    "{size:?} {dpi}: ({x}, {y}) must be the game's"
                );
            }
        }
    }

    /// A frame with everything a player has in the middle of a match: the tab full, a factory with its queue
    /// selected, groups, the time, an alert and one row of mission text.
    fn full_stats() -> HudStats {
        let of = |count, sign| crate::hud_mounts::GroupCell {
            count,
            sign: Some(sign),
            in_use: false,
        };
        let mut groups = crate::hud_mounts::GroupCells::default();
        groups[0] = of(12, sf_ui::Sign::Soldier);
        groups[1] = of(5, sf_ui::Sign::Vehicle);
        let mut stats = HudStats {
            selected: 1,
            production: foot_lines(),
            panel: Some(factory(5)),
            clock: Some("12:47".to_owned()),
            units: Some(34),
            groups: Some(groups),
            mission_lines: vec!["Hold the bridge until the convoy has passed it".to_owned()],
            ..sidebar_stats()
        };
        let power = crate::sidebar::PowerReading {
            made: 200,
            used: 140,
        };
        stats.sidebar.as_mut().unwrap().power = Some(power);
        stats
    }

    /// What the HUD covers, measured on the plates that were drawn: the blocks, the mounts, the plate at the
    /// top and one row of mission text stay under the budget of `hud.ron` at the two pinned sizes.
    #[test]
    fn a_drawn_frame_covers_no_more_than_the_budget() {
        let budget = hud_layout::shipped_look().coverage_permille;
        for (size, most, least) in [
            ((1920_u32, 1080_u32), budget.0, 150.0),
            ((1536, 864), budget.1, 120.0),
        ] {
            let mut hud = hud_with_minimap();
            run(&mut hud, size, 1.0, UiInput::default(), full_stats());
            let m = material();
            let looks = [&m.block, &m.mount, &m.centre, &m.text_plate];
            let drawn: Vec<Vec<Rect>> = looks.iter().map(|l| hud.ui.boxes_of(l)).collect();
            let counts: Vec<usize> = drawn.iter().map(Vec::len).collect();
            assert_eq!(counts, [3, 2, 1, 1], "all of it is drawn");
            let plates: Vec<Rect> = drawn.into_iter().flatten().collect();
            let covered = (0..size.0 * size.1)
                .map(|i| ((i % size.0) as f32 + 0.5, (i / size.0) as f32 + 0.5))
                .filter(|&(x, y)| plates.iter().any(|p| p.contains(x, y)))
                .count();
            let permille = covered as f64 * 1000.0 / f64::from(size.0 * size.1);
            println!("{size:?}: {covered} px, {permille:.1} permille");
            assert!(permille <= f64::from(most), "{size:?}: {permille}");
            assert!(permille > least, "{size:?}: {permille}");
        }
    }

    /// The guard on a full HUD with the deck at rest: 987 measured, a factory with units and a tooltip.
    const MOST_QUADS: usize = 1000;

    /// The guard on the dearest HUD, 1136 measured: that selection beside a deck in which every structure waits for
    /// credits.
    const MOST_QUADS_DEAREST: usize = 1160;

    /// Guard on the quads of the whole HUD (WP11.17m-2, the first one): a full frame at the two pinned sizes.
    /// A quad more for each of many parts is seen here before it is a cost.
    #[test]
    fn the_whole_hud_stays_under_its_quads() {
        for size in [(1920, 1080), (1366, 768)] {
            let mut hud = hud_with_minimap();
            run(&mut hud, size, 1.0, UiInput::default(), full_stats());
            let quads = hud.ui.draw_list().quad_count();
            println!("{size:?}: {quads} quads");
            assert!(quads < MOST_QUADS, "{size:?}: {quads}");
            assert!(quads > 500, "{size:?}: {quads}");
            // With the command buttons, live and off, the pointer on one (its tooltip).
            for (name, panel) in [
                (
                    "unit",
                    Panel::One(one("light tank", Some((900, 1000)), Some("moving"))),
                ),
                ("group", kinds(6)),
                ("factory", factory(5)),
                ("factory and units", {
                    let Panel::One(mut f) = factory(5) else {
                        unreachable!()
                    };
                    f.tag = Some("first of 3 selected".to_owned());
                    Panel::One(f)
                }),
            ] {
                for live in [true, false] {
                    // Off, of the units' only the two that need a weapon can be.
                    let stats = || {
                        let mut stats = with_buttons(panel.clone(), live);
                        let bar = stats.commands.as_mut().unwrap();
                        for item in bar.items.iter_mut().filter(|_| !bar.factory) {
                            item.live |= !item.what.needs_weapon();
                        }
                        stats
                    };
                    run(&mut hud, size, 1.0, UiInput::default(), stats());
                    let slot = hud.layout().unwrap().selection_slot.unwrap();
                    let look = match live {
                        true => &material().button,
                        false => &material().button_dead,
                    };
                    let inside = |r: &Rect| slot.contains(r.center().0, r.center().1);
                    let at = hud.ui.boxes_of(look).into_iter().find(inside).unwrap();
                    let input = UiInput {
                        cursor: Some(at.center()),
                        ..UiInput::default()
                    };
                    run(&mut hud, size, 1.0, input, stats());
                    let quads = hud.ui.draw_list().quad_count();
                    println!("{size:?}: {quads} quads, {name}, live {live}");
                    assert!(quads < MOST_QUADS, "{size:?} {name}: {quads}");
                }
            }
        }
    }

    /// The dearest HUD we know of: a factory with a full queue selected with units, and the deck of
    /// `sidebar_cost::dearest` (the credits have run out while every structure goes up).
    fn dearest_stats() -> HudStats {
        let look = crate::sidebar_view::shipped_look();
        let Panel::One(mut f) = factory(5) else {
            unreachable!()
        };
        f.tag = Some("first of 3 selected".to_owned());
        let mut stats = with_buttons(Panel::One(f), true);
        let deck = stats.sidebar.as_mut().unwrap();
        for (item, words) in deck.items.iter_mut().zip(&mut deck.waiting_words) {
            (item.count, item.affordable, item.progress) = (9, false, Some(420));
            item.waiting = Some(crate::sidebar::Waiting::Credits);
            *words = Some(look.words.waiting_credits.clone());
        }
        (deck.credits, deck.waiting_for_credits) = (Some(0), true);
        deck.chosen = Some(deck.items[1].kind);
        stats
    }

    /// The guard on [`dearest_stats`], with the pointer on each tile and each command button in turn. Only a guard:
    /// the buffers grow, nothing is left out above it.
    #[test]
    fn the_dearest_hud_stays_under_its_quads() {
        let stats = dearest_stats;
        let mut most = 0;
        for size in [(1920, 1080), (1366, 768)] {
            let mut hud = hud_with_minimap();
            run(&mut hud, size, 1.0, UiInput::default(), stats());
            let slot = hud.layout().unwrap().selection_slot.unwrap();
            let buttons = hud.ui.boxes_of(&material().button).into_iter();
            let mut at: Vec<_> = buttons
                .map(|b| b.center())
                .filter(|c| slot.contains(c.0, c.1))
                .collect();
            assert_eq!(at.len(), 6);
            let screen = Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32);
            let deck = crate::sidebar_layout::layout(screen, 1.0, 4.0, true);
            let tiles = stats().sidebar.unwrap().items.len();
            assert_eq!(tiles, 10);
            at.extend((0..tiles).map(|n| deck.slot(n).center()));
            for cursor in at {
                let input = UiInput {
                    cursor: Some(cursor),
                    ..UiInput::default()
                };
                run(&mut hud, size, 1.0, input, stats());
                let quads = hud.ui.draw_list().quad_count();
                println!("{size:?} {cursor:?}: {quads} quads");
                most = most.max(quads);
            }
        }
        println!("the dearest: {most} quads");
        assert!(most > MOST_QUADS, "{most}: the deck is not the dearest");
        assert!(most < MOST_QUADS_DEAREST, "{most}");
    }

    /// A press on the cell of a group asks for that group and for nothing else, and the runner gives it to the
    /// loop that serves the number keys: recall, assign and centre are one piece of code for both.
    #[test]
    fn a_click_on_a_group_cell_does_what_its_key_does() {
        let mut hud = hud_with_minimap();
        run(
            &mut hud,
            (1920, 1080),
            1.0,
            UiInput::default(),
            full_stats(),
        );
        assert_eq!(hud.take_group_click(), None);
        let cells = hud.layout().unwrap().minimap.unwrap().cells;
        for (n, cell) in cells.iter().enumerate() {
            let mut input = UiInput {
                cursor: Some(cell.center()),
                ..UiInput::default()
            };
            (input.pressed[0], input.down[0]) = (true, true);
            run(&mut hud, (1920, 1080), 1.0, input, full_stats());
            assert!(hud.ui.press_consumed(sf_ui::MouseButton::Left), "cell {n}");
            assert_eq!(hud.take_group_click(), Some(n));
            assert_eq!(hud.take_group_click(), None, "once");
            assert!(hud.take_sidebar_actions().is_empty());
        }
        let src = include_str!("runner.rs").replace("\r\n", "\n");
        let one = src
            .split("let clicked = self.hud.take_group_click();")
            .nth(1);
        let one = one.expect("the runner takes the click");
        let (before, after) = one
            .split_once("if !actions.pressed(action) && clicked != Some(n) {")
            .expect("a key or a click, one path");
        assert!(before.len() < 200 && after[..900].contains("recall_group"));
        assert!(after[..900].contains("assign_group"));
    }

    /// The plate at the top and the notices take the pointer where they are drawn and nothing beside them,
    /// and leave the window's edge to the edge scroll; an alert and a mission text take none.
    #[test]
    fn the_plates_at_the_top_take_only_their_own_clicks() {
        let stats = || HudStats {
            alert: Some("Base under attack".to_owned()),
            notice_line: Some("Game saved".to_owned()),
            ..full_stats()
        };
        for (size, dpi) in [((1920, 1080), 1.0), ((1366, 768), 1.0), ((1280, 720), 2.0)] {
            let mut hud = hud_with_minimap();
            run(&mut hud, size, dpi, UiInput::default(), stats());
            let l = hud.layout().unwrap().clone();
            let m = material();
            let hit = l.centre_hit(hud.edge_band);
            assert!(hit.y >= hud.edge_band && hit.bottom() == l.centre.bottom());
            let [notice] = hud.ui.boxes_of(&m.notice)[..] else {
                panic!("one notice");
            };
            for r in [hit, notice] {
                let (cx, cy) = r.center();
                for (x, y) in [
                    (cx, cy),
                    (r.x + 1.0, r.y + 1.0),
                    (r.right() - 1.0, r.bottom() - 1.0),
                ] {
                    assert!(
                        hud.ui.blocks_pointer_at(x, y),
                        "{size:?}: ({x}, {y}) in {r:?}"
                    );
                }
                for (x, y) in [
                    (r.x - 1.0, cy),
                    (r.right() + 1.0, cy),
                    (cx, r.y - 1.0),
                    (cx, r.bottom() + 1.0),
                ] {
                    assert!(
                        !hud.ui.blocks_pointer_at(x, y),
                        "{size:?}: ({x}, {y}) by {r:?}"
                    );
                }
            }
            for plate in [&m.text_plate, &m.alert_plate] {
                let [at] = hud.ui.boxes_of(plate)[..] else {
                    panic!("an alert and a mission text");
                };
                let (x, y) = at.center();
                assert!(!hud.ui.blocks_pointer_at(x, y), "{size:?}: {at:?}");
            }
        }
    }

    /// An alert stands over the mission text, at the same edge, and a text of many words has three rows, each
    /// of them on its plate.
    #[test]
    fn an_alert_stands_over_the_mission_text() {
        let m = material();
        for size in [(1920, 1080), (1366, 768)] {
            let long = "Hold the bridge until the convoy has passed it and then go back ".repeat(6);
            let stats = |alert: Option<&str>| HudStats {
                alert: alert.map(str::to_owned),
                mission_lines: vec![long.clone()],
                ..sidebar_stats()
            };
            let mut hud = hud_with_minimap();
            hud.ui.record_texts();
            run(&mut hud, size, 1.0, UiInput::default(), stats(None));
            assert!(hud.ui.boxes_of(&m.alert_plate).is_empty());
            let quiet = hud.ui.boxes_of(&m.text_plate)[0];
            let mission = hud.layout().unwrap().mission;
            assert_eq!((quiet.x, quiet.y), (mission.x, mission.y));
            run(
                &mut hud,
                size,
                1.0,
                UiInput::default(),
                stats(Some("Low power")),
            );
            let alert = hud.ui.boxes_of(&m.alert_plate)[0];
            let under = hud.ui.boxes_of(&m.text_plate)[0];
            assert_eq!((alert.x, alert.y), (mission.x, mission.y));
            assert!(under.y > alert.bottom() && under.x == alert.x);
            assert_eq!(texts_in(&hud, alert).len(), 1);
            let rows = texts_in(&hud, under);
            assert_eq!(rows.len(), 3, "{rows:?}");
            assert!(rows[2].0.ends_with("..."));
            assert!(rows.iter().all(|(_, b)| b.bottom() <= under.bottom()));
        }
    }

    /// The dots toggle stands over a corner of the map and takes the pointer there: a click flips the dots
    /// and does not move the camera, which a press on the map beside it does.
    #[test]
    fn the_dots_toggle_is_over_the_map_and_a_click_flips_it() {
        let mut hud = hud_with_minimap();
        let size = (1920, 1080);
        run(&mut hud, size, 1.0, UiInput::default(), HudStats::default());
        let block = hud.layout().unwrap().minimap.unwrap();
        let toggle = block.toggle;
        assert!(
            block.map.contains(toggle.x, toggle.y)
                && block
                    .map
                    .contains(toggle.right() - 1.0, toggle.bottom() - 1.0)
        );
        assert!(hud.show_dots);
        let press_at = |(x, y): (f32, f32)| UiInput {
            cursor: Some((x, y)),
            down: [true, false, false],
            pressed: [true, false, false],
            ..UiInput::default()
        };
        // Where a frame with `input` leaves the camera.
        let focus = |hud: &mut Hud, input: UiInput| {
            let (views, table) = SimSnapshot::test_views(&[]);
            let snap = SimSnapshot::of_views(views, table);
            let config = CameraConfig {
                map_size: DVec2::new(256.0, 256.0),
                ..CameraConfig::default()
            };
            let mut camera = Camera::new(config, size.0, size.1);
            camera.set_focus(DVec2::new(200.0, 60.0));
            let ghosts = GhostBook::new();
            let stats = HudStats::default();
            hud.frame_from(input, size, 1.0, &mut camera, &snap, &ghosts, stats, None);
            camera.focus()
        };
        let at_rest = focus(&mut hud, UiInput::default());
        assert_eq!(focus(&mut hud, press_at(toggle.center())), at_rest);
        let (x, y) = toggle.center();
        let release = UiInput {
            cursor: Some((x, y)),
            released: [true, false, false],
            ..UiInput::default()
        };
        assert_eq!(focus(&mut hud, release), at_rest);
        assert!(!hud.show_dots, "a click on the toggle turns the dots off");
        let beside = (toggle.right() + 30.0, toggle.bottom() + 30.0);
        assert_ne!(focus(&mut hud, press_at(beside)), at_rest);
    }

    /// The toggle's tooltip says what a click would do, stands over the block (so it covers nothing of the
    /// map) and inside the window, and only shows while the pointer is on the toggle.
    #[test]
    fn the_toggle_says_what_it_does() {
        let words = &crate::hud_layout::shipped_look().words;
        for (size, dpi) in [((1920, 1080), 1.0), ((1366, 768), 1.0), ((1366, 768), 2.0)] {
            let mut hud = hud_with_minimap();
            hud.ui.record_texts();
            let said = |hud: &Hud, word: &str| hud.ui.texts().find(|t| t.0 == word).map(|t| t.1);
            run(&mut hud, size, dpi, UiInput::default(), full_stats());
            assert_eq!(said(&hud, &words.marks_hide), None);
            let block = hud.layout().unwrap().minimap.unwrap();
            let on = UiInput {
                cursor: Some(block.toggle.center()),
                ..UiInput::default()
            };
            for (shown, word) in [(true, &words.marks_hide), (false, &words.marks_show)] {
                hud.show_dots = shown;
                run(&mut hud, size, dpi, on, full_stats());
                let at = said(&hud, word).unwrap_or_else(|| panic!("{size:?}: {word}"));
                assert!(
                    at.bottom() <= block.groups.y && at.y >= 0.0,
                    "{size:?}: {at:?}"
                );
                assert!(
                    at.x >= 0.0 && at.right() <= size.0 as f32,
                    "{size:?}: {at:?}"
                );
            }
        }
    }

    /// WP11.17m-5: the hint of each command button that waits for a click stands whole on its plate, inside the
    /// window and clear of the mission text, at every size the HUD is made for.
    #[test]
    fn no_hint_of_a_waiting_button_is_cut() {
        let words = &hud_layout::shipped_look().words.commands;
        let hints = [&words.attack, &words.guard, &words.fire, &words.rally];
        let hints = hints.map(|word| word.hint.clone());
        // A text wider than the usual plate: the plate grows.
        let wide = format!("{} and {}", hints[0], hints[2]);
        for (size, dpi, user) in [
            ((1920, 1080), 1.0, 1.0),
            ((1366, 768), 1.0, 1.0),
            ((1536, 864), 1.0, 1.0),
            ((1280, 720), 1.0, 1.0),
            ((1280, 720), 1.5, 1.0),
            ((1280, 720), 1.0, 2.0),
            ((1920, 1080), 1.0, 2.0),
            ((2560, 1440), 2.0, 1.0),
            ((3440, 1440), 1.0, 1.0),
            ((800, 600), 1.0, 1.0),
        ] {
            let at_full = size == (1920, 1080) && user == 1.0;
            for hint in hints.iter().chain(at_full.then_some(&wide)) {
                let what = format!("{size:?} x{dpi} x{user}: {hint}");
                let mut hud = hud_with_minimap();
                hud.ui.record_texts();
                hud.set_user_scale(user);
                let stats = HudStats {
                    build_line: Some(hint.clone()),
                    mission_lines: vec!["Hold the bridge until the convoy has passed".to_owned()],
                    ..sidebar_stats()
                };
                run(&mut hud, size, dpi, UiInput::default(), stats);
                let l = hud.layout().unwrap().clone();
                let text = hud.ui.texts().find(|(t, _)| t == hint);
                let (_, text) = text.unwrap_or_else(|| panic!("{what}: cut"));
                let plates = hud.ui.boxes_of(&material().notice);
                let plate = plates.iter().find(|p| p.contains(text.x, text.center().1));
                let plate = plate.unwrap_or_else(|| panic!("{what}: no plate"));
                assert!(text.right() < plate.right(), "{what}");
                assert!(plate.x >= l.notice_room.0.floor(), "{what}: {plate:?}");
                assert!(plate.right() <= l.notice_room.1.ceil(), "{what}: {plate:?}");
                assert_eq!(plate.w > l.notice.w, *hint == wide, "{what}: {plate:?}");
            }
        }
    }

    /// Two objectives, one done and one open, and the key that folds them.
    fn two_objectives() -> crate::objectives::Objectives {
        use crate::objectives::State;
        crate::objectives::Objectives {
            rows: vec![
                ("Establish a base".to_owned(), State::Done),
                ("Secure the road junction".to_owned(), State::Open),
            ],
            key: Some("M".to_owned()),
        }
    }

    /// WP12.8-8: the panel of the objectives stands clear of every notice plate, however long the notices are, at
    /// every window size.
    #[test]
    fn the_objectives_stand_clear_of_the_notices() {
        let long = " and a very long reason why this place will not do".repeat(12);
        let stats = HudStats {
            build_line: Some(format!("Power plant: choose a place{long}")),
            notice_line: Some(format!("Game saved{long}")),
            objectives: Some(two_objectives()),
            ..sidebar_stats()
        };
        for (size, dpi) in [
            ((1920, 1080), 1.0),
            ((1280, 720), 1.0),
            ((1280, 720), 1.5),
            ((3440, 1440), 1.0),
        ] {
            let mut hud = hud_with_minimap();
            run(&mut hud, size, dpi, UiInput::default(), stats.clone());
            let panel = hud.objectives().at.expect("the panel is drawn");
            let plates = hud.ui.boxes_of(&material().notice);
            assert_eq!(plates.len(), 2, "{size:?}: both notices");
            for plate in plates {
                let apart = panel.x >= plate.right()
                    || plate.x >= panel.right()
                    || panel.y >= plate.bottom()
                    || plate.y >= panel.bottom();
                assert!(apart, "{size:?}: {panel:?} over {plate:?}");
            }
        }
    }

    /// WP12.8-8: the key of the objectives folds the list and opens it again, it is the bound key and no other that
    /// does it, and it does nothing while no panel is on the screen.
    #[test]
    fn the_key_folds_the_objectives_and_opens_them_again() {
        use sf_engine::winit::event::ElementState;
        use sf_engine::winit::keyboard::KeyCode;
        use sf_engine::{ActionState, Bindings, InputState};
        let bindings = Bindings::builtin();
        let press = |key: KeyCode| {
            let mut input = InputState::new();
            input.set_window_size(800, 600);
            input.key_event(key, ElementState::Pressed, false);
            let mut state = ActionState::default();
            state.update(&input, &bindings);
            state
        };
        let size = (1920, 1080);
        let with = |objectives| HudStats {
            objectives,
            ..sidebar_stats()
        };
        let mut hud = hud_with_minimap();
        run(
            &mut hud,
            size,
            1.0,
            UiInput::default(),
            with(Some(two_objectives())),
        );
        assert!(hud.objectives().at.is_some() && !hud.objectives_folded());
        hud.objectives_key(&press(KeyCode::KeyK));
        assert!(!hud.objectives_folded(), "another key");
        hud.objectives_key(&press(KeyCode::KeyM));
        assert!(hud.objectives_folded());
        hud.objectives_key(&press(KeyCode::KeyM));
        assert!(!hud.objectives_folded(), "and open again");
        // No panel in the frame: the key has nothing to fold.
        let mut bare = hud_with_minimap();
        run(&mut bare, size, 1.0, UiInput::default(), with(None));
        bare.objectives_key(&press(KeyCode::KeyM));
        assert!(!bare.objectives_folded());
    }

    /// The notice strip: every line of it, however long, is drawn, and stays between the two top
    /// clusters and clear of the other blocks.
    #[test]
    fn the_notice_strip_stays_between_the_top_clusters() {
        let long = " and a very long reason why this place will not do".repeat(12);
        let stats = HudStats {
            build_line: Some(format!("Power plant: choose a place{long}")),
            notice_line: Some(format!("Game saved{long}")),
            replay: Some(ReplayHud {
                line: format!("REPLAY 4x (3.6x) - 12:40 / 30:00{long}"),
                verdict: None,
            }),
            mission_lines: vec!["Hold the bridge until the convoy has passed".to_owned()],
            ..sidebar_stats()
        };
        for (size, dpi) in [
            ((1920, 1080), 1.0),
            ((1280, 720), 1.0),
            ((1280, 720), 1.5),
            ((800, 600), 1.0),
            ((3440, 1440), 1.0),
        ] {
            let mut hud = hud_with_minimap();
            hud.ui.record_texts();
            run(&mut hud, size, dpi, UiInput::default(), stats.clone());
            let l = hud.layout().unwrap().clone();
            let others = [
                l.credits,
                l.deck,
                l.centre,
                l.minimap.unwrap().block,
                l.mission,
            ];
            for start in ["REPLAY", "Power plant", "Game saved"] {
                let (text, t) = hud
                    .ui
                    .texts()
                    .find(|(t, _)| t.starts_with(start))
                    .unwrap_or_else(|| panic!("{size:?}: {start} is not drawn"));
                assert!(text.ends_with("..."), "{size:?}: {text}");
                assert!(
                    t.x >= l.notice_room.0 && t.right() <= l.notice_room.1,
                    "{size:?}: {t:?} outside {:?}",
                    l.notice_room
                );
                for o in &others {
                    assert!(
                        !(t.x < o.right()
                            && o.x < t.right()
                            && t.y < o.bottom()
                            && o.y < t.bottom()),
                        "{size:?}: {t:?} meets {o:?}"
                    );
                }
            }
        }
    }

    /// The runner chooses the build pictures every frame it has a catalog: without that call the
    /// deck shows coloured tiles (the pin of WP11.17h's open point).
    #[test]
    fn the_runner_calls_set_sidebar_pictures_before_it_builds_the_hud() {
        let src = include_str!("runner.rs").replace("\r\n", "\n");
        let call = src
            .find("if self.start.ready() {\n            self.load_build_pictures();")
            .expect("the frame chooses the pictures of the local faction");
        let load = src
            .find("self.hud.set_sidebar_pictures(local_faction(), tint);")
            .expect("the pictures are those of the local faction");
        let frame = src
            .find("\n            .frame(ctx, &mut self.camera, &self.snap, &self.ghosts, stats, menu);")
            .expect("the runner builds the HUD frame");
        assert!(
            call < frame,
            "the pictures are chosen before the frame is built"
        );
        let guard = src[..load].rfind("if self.catalog.is_some()").unwrap();
        assert!(load - guard < 300, "inside the catalog check");
        // And the start reads them before the scene is first drawn (WP11.12t).
        assert!(src.contains("Step::Pictures => self.load_build_pictures(),"));
    }

    // ---- WP11.17i part two: the selection panel, the mission cut, the setting, --no-hud ----

    use crate::selection_panel::{Entry, Group, Livery, One, Panel, Queue, Tile};

    fn one(name: &str, health: Option<(u32, u32)>, state: Option<&str>) -> One {
        One {
            id: Some(sf_sim::EntityId::new(1, 0)),
            kind: sf_sim::Kind(1),
            name: name.to_owned(),
            livery: Some(Livery {
                faction: sf_data::units::Faction::Meridian,
                tint: Color(191, 47, 47, 255),
            }),
            other: None,
            health,
            state: state.map(str::to_owned),
            tag: None,
            queue: None,
        }
    }

    /// A factory of `queued` items, the front one at 42 %, waiting for credits.
    fn factory(queued: usize) -> Panel {
        let mut f = one("vehicle factory", Some((900, 1000)), None);
        let mut status = Line::new(Part::Status, "waiting for credits", Tone::Warn);
        status.brief = Some("waiting: credits".to_owned());
        f.queue = Some(Queue {
            status,
            tiles: (0..queued)
                .map(|i| Tile {
                    kind: sf_sim::Kind(i as u16 + 10),
                    name: "tank".to_owned(),
                    permille: (i == 0).then_some(425),
                    waits: true,
                })
                .collect(),
            ..Queue::idle()
        });
        Panel::One(f)
    }

    fn foot_lines() -> Vec<Line> {
        vec![
            Line::new(Part::Foot, "rally point set", Tone::Plain),
            Line::new(
                Part::Foot,
                "next: harvester (1400 credits, 5 s)",
                Tone::Plain,
            ),
        ]
    }

    /// The words the HUD drew in the selection slot.
    fn slot_words(hud: &Hud) -> Vec<String> {
        let slot = hud.layout().unwrap().selection_slot.unwrap();
        texts_in(hud, slot)
            .into_iter()
            .map(|(t, _)| t.to_lowercase())
            .collect()
    }

    /// One thing: its name, its health as a number, what it is doing and a tag for an enemy; the plate
    /// is drawn as one block on the slot's lower edge.
    #[test]
    fn the_panel_of_one_unit_has_name_health_and_state() {
        for (size, scale) in [((1280, 720), 1.0), ((1920, 1080), 1.0), ((1280, 720), 2.0)] {
            let mut hud = hud_with_minimap();
            hud.ui.record_texts();
            hud.set_user_scale(scale);
            let mut unit = one("rifleman", Some((35, 50)), Some("moving"));
            unit.other = Some(crate::selection_panel::Other {
                word: "enemy".to_owned(),
                hostile: true,
            });
            let stats = HudStats {
                selected: 1,
                panel: Some(Panel::One(unit)),
                ..sidebar_stats()
            };
            run(&mut hud, size, 1.0, UiInput::default(), stats);
            let words = slot_words(&hud).join("|");
            for want in ["rifleman", "35| / 50", "enemy", "moving"] {
                assert!(words.contains(want), "{size:?} x{scale}: {want} in {words}");
            }
            // No "1 selected": the panel has the name.
            assert!(!words.contains("1 selected"), "{words}");
            let slot = hud.layout().unwrap().selection_slot.unwrap();
            assert!(
                hud.ui
                    .blocks_pointer_at(slot.center().0, slot.bottom() - 2.0)
            );
        }
    }

    /// The tiles of the factory's queue in the last frame, and what the place behind them says it stands for.
    fn queue_tiles(hud: &Hud) -> (usize, usize) {
        let slot = hud.layout().unwrap().selection_slot.unwrap();
        let tiles = hud.ui.boxes_of(&material().tile);
        let left = slot_words(hud)
            .iter()
            .filter_map(|w| w.strip_prefix('+')?.parse::<usize>().ok())
            .sum();
        let shown = tiles.iter().filter(|t| slot.contains(t.x, t.y)).count();
        (shown, left)
    }

    /// The heading is in capitals and the other words begin with one ("RIFLEMAN", "Idle"), in the display face, and
    /// the last tile of a queue too long for the panel says how many items it stands for.
    #[test]
    fn the_panel_says_names_in_capitals_and_counts_the_items_behind_the_last_tile() {
        assert_eq!(crate::production_view::FACE, sf_ui::Face::Display);
        assert_eq!(
            crate::production_view::sentence("vehicle factory"),
            "Vehicle factory"
        );
        let mut hud = hud_with_minimap();
        hud.ui.record_texts();
        let stats = HudStats {
            selected: 1,
            panel: Some(Panel::One(one("rifleman", Some((35, 50)), Some("idle")))),
            ..sidebar_stats()
        };
        run(&mut hud, (1920, 1080), 1.0, UiInput::default(), stats);
        let slot = hud.layout().unwrap().selection_slot.unwrap();
        let raw: Vec<String> = texts_in(&hud, slot).into_iter().map(|(t, _)| t).collect();
        assert!(
            raw.iter().any(|t| t == "RIFLEMAN") && raw.iter().any(|t| t == "Idle"),
            "{raw:?}"
        );
        // Twelve queued items do not all get a tile at 1280 x 720: the last tile counts the rest.
        for queued in [12usize, 20] {
            let mut hud = hud_with_minimap();
            hud.ui.record_texts();
            let stats = HudStats {
                selected: 1,
                panel: Some(factory(queued)),
                ..sidebar_stats()
            };
            run(&mut hud, (1280, 720), 1.0, UiInput::default(), stats);
            let words = slot_words(&hud);
            let (shown, more) = queue_tiles(&hud);
            assert!(shown > 0 && more > 0, "{queued} queued: {words:?}");
            assert_eq!(shown + more, queued, "{queued} queued: {words:?}");
        }
    }

    /// A group: a count for each kind, the most numerous first, and "+N" for what has no place.
    #[test]
    fn the_panel_of_a_group_counts_each_kind_and_says_how_many_more() {
        let entry = |k: u16, n: u32| Entry {
            kind: sf_sim::Kind(k),
            name: format!("kind{k}"),
            count: n,
            hp: 50,
            max_hp: 100,
            units: vec![500; n as usize],
        };
        let mut hud = hud_with_minimap();
        hud.ui.record_texts();
        let group = Group {
            total: 9,
            entries: vec![entry(1, 5), entry(2, 3), entry(3, 1)],
        };
        let stats = HudStats {
            selected: 9,
            panel: Some(Panel::Group(group)),
            ..sidebar_stats()
        };
        run(&mut hud, (1920, 1080), 1.0, UiInput::default(), stats);
        let words = slot_words(&hud);
        for want in ["9 selected", "5x", "3x", "1x"] {
            assert!(words.iter().any(|w| w == want), "{want} in {words:?}");
        }
        // Twenty kinds do not all have a place: the last place counts the units of the ones left out.
        let many = Group {
            total: 200,
            entries: (1..=20).map(|k| entry(k, 10)).collect(),
        };
        let stats = HudStats {
            selected: 200,
            panel: Some(Panel::Group(many)),
            ..sidebar_stats()
        };
        run(&mut hud, (1920, 1080), 1.0, UiInput::default(), stats);
        let words = slot_words(&hud);
        let shown = words.iter().filter(|w| w.ends_with('x')).count();
        let left: usize = words
            .iter()
            .filter_map(|w| w.strip_prefix('+')?.parse::<usize>().ok())
            .sum();
        assert!(shown >= 3 && left > 0, "{words:?}");
        assert_eq!(shown * 10 + left, 200, "{words:?}");
    }

    /// The bar of units or of a factory, with all buttons live or all off.
    fn bar(factory: bool, live: bool) -> crate::command_bar::CommandBar {
        use crate::command_bar::{CommandBar, CommandButton, CommandItem};
        let all = match factory {
            true => CommandButton::FACTORY.to_vec(),
            false => CommandButton::UNITS.to_vec(),
        };
        let bindings = sf_engine::Bindings::builtin();
        let item = |what: CommandButton| CommandItem {
            what,
            live,
            aiming: false,
            set: false,
            key: what
                .action()
                .and_then(|a| crate::settings::primary_key_name(&bindings, a)),
        };
        CommandBar {
            items: all.into_iter().map(item).collect(),
            factory,
        }
    }

    /// What the panel shows in the tests of the buttons: a unit, a group of `kinds`, a factory.
    /// A factory that is tagged as the first of several has units with it, whose buttons these are.
    fn with_buttons(panel: Panel, live: bool) -> HudStats {
        let factory = matches!(&panel, Panel::One(o) if o.queue.is_some() && o.tag.is_none());
        HudStats {
            selected: 1,
            panel: Some(panel),
            commands: Some(bar(factory, live)),
            ..full_stats()
        }
    }

    fn kinds(n: u16) -> Panel {
        let entry = |k: u16| Entry {
            kind: sf_sim::Kind(k),
            name: format!("kind{k}"),
            count: 3,
            hp: 50,
            max_hp: 100,
            units: vec![1000, 500, 100],
        };
        Panel::Group(Group {
            total: usize::from(n) * 3,
            entries: (1..=n).map(entry).collect(),
        })
    }

    /// WP11.17m-5: at the sizes the HUD is made for every selection has its buttons, on the plate, each its own
    /// place, and beside a group at least two kinds have a card. A press on one asks for that button once and
    /// is the panel's; one that is off asks for nothing and is the panel's too. The tooltip says the name and
    /// the key.
    #[test]
    fn every_command_button_has_its_place_and_its_press() {
        type Case = (&'static str, fn() -> Panel);
        let cases: [Case; 7] = [
            ("factory and units", || {
                let Panel::One(mut f) = factory(5) else {
                    unreachable!()
                };
                f.tag = Some("first of 3 selected".to_owned());
                Panel::One(f)
            }),
            ("unit", || {
                Panel::One(one("light tank", Some((90, 100)), Some("moving")))
            }),
            ("two kinds", || kinds(2)),
            ("six kinds", || kinds(6)),
            ("factory", || factory(5)),
            ("idle factory", || factory(0)),
            ("one kind", || kinds(1)),
        ];
        let words = &crate::hud_layout::shipped_look().words.commands;
        for (size, scale) in [
            ((1920_u32, 1080_u32), 1.0),
            ((1366, 768), 1.0),
            ((1280, 720), 1.0),
            ((2560, 1440), 2.0),
        ] {
            for (name, panel) in cases {
                let what = format!("{name} at {size:?} x{scale}");
                let mut hud = hud_with_minimap();
                hud.ui.record_texts();
                run(
                    &mut hud,
                    size,
                    scale,
                    UiInput::default(),
                    with_buttons(panel(), true),
                );
                assert_eq!(hud.take_command_click(), None, "{what}");
                let slot = hud.layout().unwrap().selection_slot.unwrap();
                let m = material();
                let of = |hud: &Hud, look| -> Vec<Rect> {
                    let inside = |r: &Rect| slot.contains(r.center().0, r.center().1);
                    hud.ui.boxes_of(look).into_iter().filter(inside).collect()
                };
                let places = of(&hud, &m.button);
                let bar = with_buttons(panel(), true).commands.unwrap();
                assert_eq!(places.len(), bar.items.len(), "{what}: all of them");
                // The names stand at one height in their buttons, the one without a key too.
                let tops: Vec<f32> = bar
                    .items
                    .iter()
                    .zip(&places)
                    .filter_map(|(item, at)| {
                        let name = &item.what.word(words).name;
                        let mut texts = hud.ui.texts();
                        let mine = |(t, r): &(&str, Rect)| {
                            *t == name && at.contains(r.center().0, r.center().1)
                        };
                        texts.find(mine).map(|(_, r)| r.y - at.y)
                    })
                    .collect();
                assert_eq!(tops.len(), places.len(), "{what}: the names");
                assert!(tops.iter().all(|t| *t == tops[0]), "{what}: {tops:?}");
                for (i, a) in places.iter().enumerate() {
                    assert!(
                        a.x >= slot.x && a.right() <= slot.right() && a.bottom() <= slot.bottom(),
                        "{what}: {a:?} in {slot:?}"
                    );
                    for b in &places[i + 1..] {
                        assert!(a.right() <= b.x || a.bottom() <= b.y, "{what}: {a:?} {b:?}");
                    }
                }
                if name == "factory and units" {
                    let (shown, more) = queue_tiles(&hud);
                    assert_eq!(shown + more, 5, "{what}: the queue stays");
                }
                if name == "six kinds" {
                    let cards = slot_words(&hud).iter().filter(|w| w.ends_with('x')).count();
                    assert!(cards >= 2, "{what}: {cards} cards");
                }
                for (item, at) in bar.items.iter().zip(&places) {
                    let mut press = UiInput {
                        cursor: Some(at.center()),
                        ..UiInput::default()
                    };
                    (press.pressed[0], press.down[0]) = (true, true);
                    run(&mut hud, size, scale, press, with_buttons(panel(), true));
                    assert!(hud.ui.press_consumed(MouseButton::Left), "{what}");
                    assert_eq!(hud.take_command_click(), Some(item.what), "{what}");
                    assert_eq!(hud.take_command_click(), None, "once");
                    let word = item.what.word(words);
                    let key = item.key.as_deref().unwrap_or("");
                    for line in [word.name.clone(), word.key.replace("{key}", key)] {
                        let above =
                            |(t, r): &(&str, Rect)| *t == line && r.bottom() <= slot.bottom();
                        assert!(hud.ui.texts().any(|t| above(&t)), "{what}: {line:?}");
                    }
                    run(&mut hud, size, scale, press, with_buttons(panel(), false));
                    assert!(hud.ui.press_consumed(MouseButton::Left), "{what}, off");
                    assert_eq!(hud.take_command_click(), None, "{what}, off");
                }
            }
        }
    }

    /// The key in the corner of a button that can be used has the ink of the name, not the second ink, which does not
    /// read on the light corner (`the_inks_read_on_the_lightest_paint` holds that ink to the button).
    #[test]
    fn the_key_of_a_button_has_the_ink_of_its_name() {
        let ink = material().ink.bone;
        for size in [(1920, 1080), (1366, 768)] {
            let mut hud = hud_with_minimap();
            hud.ui.record_texts();
            let stats = with_buttons(kinds(2), true);
            run(&mut hud, size, 1.0, UiInput::default(), stats);
            let slot = hud.layout().unwrap().selection_slot.unwrap();
            for key in ["F", "C", "H", "X", "Ctrl"] {
                let mut texts = hud.ui.texts();
                let at =
                    texts.find(|(t, r)| *t == key && slot.contains(r.center().0, r.center().1));
                let at = at.unwrap_or_else(|| panic!("{size:?}: {key}")).1;
                let glyphs = hud.ui.draw_list().vertices.chunks_exact(4).filter(|q| {
                    let (a, b) = (q[0].pos, q[2].pos);
                    q[0].texture() == sf_ui::Texture::Atlas
                        && at.contains((a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5)
                });
                let inks: Vec<[u8; 4]> = glyphs.map(|q| q[0].color).collect();
                assert_eq!(inks.len(), key.len(), "{size:?}: {key}");
                let bone = [ink.0, ink.1, ink.2, ink.3];
                assert!(inks.iter().all(|c| *c == bone), "{size:?} {key}: {inks:?}");
            }
        }
    }

    /// The bright line under a command button means one thing, that the next click is for it. A rally point that
    /// is set is words, beside the status or in the button's tooltip, and the button looks like the others.
    #[test]
    fn the_bright_line_is_the_waiting_button_alone() {
        let m = material();
        for (size, scale) in [((1920, 1080), 1.0), ((1366, 768), 1.0), ((2560, 1440), 2.0)] {
            for (aiming, set) in [(false, false), (false, true), (true, false), (true, true)] {
                let what = format!("{size:?}, aiming {aiming}, set {set}");
                let stats = || {
                    let mut stats = with_buttons(factory(5), true);
                    stats.production = foot_lines();
                    let rally = &mut stats.commands.as_mut().unwrap().items[0];
                    (rally.aiming, rally.set) = (aiming, set);
                    if !set {
                        stats.production.remove(0);
                    }
                    stats
                };
                let mut hud = hud_with_minimap();
                hud.ui.record_texts();
                run(&mut hud, size, scale, UiInput::default(), stats());
                let slot = hud.layout().unwrap().selection_slot.unwrap();
                let of = |hud: &Hud, look| -> Vec<Rect> {
                    let inside = |r: &Rect| slot.contains(r.center().0, r.center().1);
                    hud.ui.boxes_of(look).into_iter().filter(inside).collect()
                };
                assert_eq!(of(&hud, &m.foot).len(), usize::from(aiming), "{what}");
                assert_eq!(of(&hud, &m.button_on).len(), usize::from(aiming), "{what}");
                assert_eq!(of(&hud, &m.button).len(), 4 - usize::from(aiming), "{what}");
                let said = |hud: &Hud| slot_words(hud).iter().any(|w| w == "rally point set");
                if size == (1920, 1080) {
                    assert_eq!(said(&hud), set, "{what}: {:?}", slot_words(&hud));
                }
                let look = if aiming { &m.button_on } else { &m.button };
                let input = UiInput {
                    cursor: Some(of(&hud, look)[0].center()),
                    ..UiInput::default()
                };
                run(&mut hud, size, scale, input, stats());
                let above = |(t, r): (&str, Rect)| t == "Rally point set" && r.bottom() <= slot.y;
                assert_eq!(hud.ui.texts().any(above), set, "{what}: the tooltip");
            }
        }
    }

    /// The queue as tiles: the front one large with its percent, the others small, and a last place that says how
    /// many are left. Where the plate has no room for the tiles the text readout stands, which counts
    /// what it leaves out: at every size every queued item is on the screen or counted.
    #[test]
    fn a_factorys_queue_is_tiles_and_loses_nothing_without_a_word() {
        for (size, scale) in [
            ((1280, 720), 1.0),
            ((1536, 864), 1.0),
            ((1920, 1080), 1.0),
            ((1280, 720), 2.0),
            ((1920, 1080), 2.0),
            ((800, 600), 1.0),
        ] {
            for queued in 0..=5usize {
                let what = format!("{size:?} x{scale}, {queued} queued");
                let mut hud = hud_with_minimap();
                hud.ui.record_texts();
                hud.set_user_scale(scale);
                let production = vec![Line::new(
                    Part::Status,
                    "vehicle factory: waiting for credits",
                    Tone::Warn,
                )]
                .into_iter()
                .chain(foot_lines())
                .chain(
                    (0..queued)
                        .map(|i| Line::new(Part::Queue, format!("{}. tank", i + 1), Tone::Plain)),
                )
                .collect();
                let stats = HudStats {
                    selected: 1,
                    production,
                    panel: Some(factory(queued)),
                    ..sidebar_stats()
                };
                run(&mut hud, size, 1.0, UiInput::default(), stats);
                let words = slot_words(&hud);
                let all = words.join("|");
                let (tiles, plus) = queue_tiles(&hud);
                let text_queue: usize = words
                    .iter()
                    .map(|w| match w.split_once(". ") {
                        Some((n, _)) if n.parse::<usize>().is_ok() => 1,
                        _ => 0,
                    } + w.strip_suffix(" more").and_then(|m| m.strip_prefix('+')?.parse().ok()).unwrap_or(0))
                    .sum();
                if tiles + plus > 0 {
                    // Tiles: every item has one or is in the count behind them.
                    assert_eq!(tiles + plus, queued, "{what}: {all}");
                    assert!(all.contains("42%"), "{what}: {all}");
                } else {
                    // The text readout: the same, in its own words.
                    assert!(queued == 0 || text_queue > 0, "{what}: {all}");
                }
                // The reason of the wait is on the screen in some form.
                assert!(all.contains("credits"), "{what}: {all}");
            }
        }
        // At 1920 x 1080 the five tiles are drawn, not the text.
        let mut hud = hud_with_minimap();
        hud.ui.record_texts();
        let stats = HudStats {
            selected: 1,
            production: foot_lines(),
            panel: Some(factory(5)),
            ..sidebar_stats()
        };
        run(&mut hud, (1920, 1080), 1.0, UiInput::default(), stats);
        let words = slot_words(&hud);
        assert_eq!(queue_tiles(&hud), (5, 0));
        let front = hud.ui.boxes_of(&material().tile);
        let slot = hud.layout().unwrap().selection_slot.unwrap();
        let sizes: Vec<_> = front
            .iter()
            .filter(|t| slot.contains(t.x, t.y))
            .map(|t| (t.w, t.h))
            .collect();
        assert_eq!(sizes[0], (96.0, 72.0), "the front one is large");
        assert!(sizes[1..].iter().all(|s| *s == (56.0, 49.0)), "{sizes:?}");
        assert!(
            words.iter().any(|w| w == "waiting for credits"),
            "{words:?}"
        );
        assert!(
            words.iter().any(|w| w.starts_with("rally point")),
            "{words:?}"
        );
    }

    /// F1 of the second review: under six rows of mission text at UI scale 2 the readout keeps two rows;
    /// the mission text gives way, the oldest first, while something is selected.
    #[test]
    fn six_rows_of_mission_text_leave_the_readout_two_rows() {
        let words_of_mission = ["hold", "the", "bridge"];
        let mission: Vec<String> = (0..4).map(|_| ["hold the bridge"; 16].join(" ")).collect();
        let is_mission = |t: &str| t.split(' ').all(|w| words_of_mission.contains(&w));
        for size in [(1280, 720), (1536, 864)] {
            let rows = |selected: u32| -> (usize, usize) {
                let mut hud = hud_with_minimap();
                hud.ui.record_texts();
                hud.set_user_scale(2.0);
                let production: Vec<Line> = match selected {
                    0 => Vec::new(),
                    _ => foot_lines()
                        .into_iter()
                        .chain([Line::new(
                            Part::Status,
                            "vehicle factory: waiting for credits",
                            Tone::Warn,
                        )])
                        .collect(),
                };
                let stats = HudStats {
                    selected,
                    production,
                    mission_lines: mission.clone(),
                    ..sidebar_stats()
                };
                run(&mut hud, size, 1.0, UiInput::default(), stats);
                let all: Vec<(String, Rect)> =
                    hud.ui.texts().map(|(t, b)| (t.to_owned(), b)).collect();
                let slot = hud.layout().unwrap().selection_slot.unwrap();
                let mission_bottom = all
                    .iter()
                    .filter(|(t, _)| is_mission(t))
                    .map(|(_, b)| b.bottom())
                    .fold(0.0f32, f32::max);
                // The readout: what is drawn in the slot under the last mission row.
                let mut readout: Vec<f32> = all
                    .iter()
                    .filter(|(t, b)| {
                        !is_mission(t) && slot.contains(b.x, b.y) && b.y >= mission_bottom
                    })
                    .map(|(_, b)| b.y.round())
                    .collect();
                readout.sort_by(f32::total_cmp);
                readout.dedup();
                (
                    all.iter().filter(|(t, _)| is_mission(t)).count(),
                    readout.len(),
                )
            };
            let (all_rows, _) = rows(0);
            let (cut_rows, readout_rows) = rows(1);
            assert!(
                all_rows >= 5,
                "{size:?}: the mission text is {all_rows} rows"
            );
            assert!(
                cut_rows >= 1 && cut_rows < all_rows,
                "{size:?}: {cut_rows} of {all_rows}"
            );
            assert!(
                readout_rows >= 2,
                "{size:?}: {readout_rows} rows of readout"
            );
        }
    }

    /// S1 of the review of #319: in a small window at UI scale 2 an alert and a message of three rows stand
    /// over the panel of what is selected. The message gives way, not the panel: it keeps one row, and the
    /// panel its height but for the pixels of rounding.
    #[test]
    fn a_message_gives_way_to_the_panel_during_an_attack() {
        let message = ["hold the bridge"; 9].join(" ");
        for size in [(1366, 768), (1280, 720), (1536, 864)] {
            for (name, panel) in [
                ("one", Panel::One(one("light tank", Some((90, 100)), None))),
                ("factory", factory(3)),
            ] {
                let drawn = |alert: bool, lines: usize| {
                    let mut hud = hud_with_minimap();
                    hud.ui.record_texts();
                    hud.set_user_scale(2.0);
                    let stats = HudStats {
                        selected: 1,
                        panel: Some(panel.clone()),
                        production: if name == "factory" {
                            foot_lines()
                        } else {
                            Vec::new()
                        },
                        alert: alert.then(|| "base under attack".to_owned()),
                        mission_lines: vec![message.clone(); lines],
                        ..sidebar_stats()
                    };
                    run(&mut hud, size, 1.0, UiInput::default(), stats);
                    let slot = hud.layout().unwrap().selection_slot.unwrap();
                    let looks = hud.ui.boxes_of(&material().block);
                    let own = looks
                        .into_iter()
                        .find(|b| b.bottom() == slot.bottom() && b.x == slot.x);
                    let rows = hud.ui.texts().filter(|t| t.0.starts_with("hold")).count();
                    (own, rows)
                };
                let (calm, _) = drawn(false, 0);
                let calm = calm.unwrap_or_else(|| panic!("{size:?} {name}: no panel at all"));
                let (attacked, rows) = drawn(true, 1);
                println!("{size:?} {name}: {calm:?}, attacked {attacked:?}, {rows} rows");
                let attacked =
                    attacked.unwrap_or_else(|| panic!("{size:?} {name}: the panel went"));
                assert_eq!(rows, 1, "{size:?} {name}");
                assert!(
                    attacked.h >= calm.h * 0.98,
                    "{size:?} {name}: {attacked:?} of {calm:?}"
                );
            }
        }
    }

    /// S4 of the review of #321: while the panel leaves of two messages one row, the HUD names both as cut, so
    /// that their time stands still; without a selection, or in a large window, neither is.
    #[test]
    fn a_message_under_the_panel_keeps_its_time() {
        let message = ["hold the bridge"; 9].join(" ");
        let cut = |size, scale: f32, selected: bool| {
            let mut hud = hud_with_minimap();
            hud.set_user_scale(scale);
            let stats = HudStats {
                selected: u32::from(selected),
                panel: selected.then(|| Panel::One(one("light tank", Some((90, 100)), None))),
                mission_lines: vec![message.clone(); 2],
                ..sidebar_stats()
            };
            run(&mut hud, size, 1.0, UiInput::default(), stats);
            hud.mission_cut()
        };
        assert_eq!(cut((1280, 720), 2.0, true), 0b11);
        assert_eq!(cut((1280, 720), 2.0, false), 0);
        assert_eq!(cut((1920, 1080), 1.0, true), 0);
    }

    /// F2 of the second review: a full status keeps its reason.
    #[test]
    fn a_short_status_keeps_its_reason() {
        use crate::production_view::{status_short, status_words};
        let name = |k: sf_sim::Kind| format!("kind{}", k.0);
        assert_eq!(
            status_short(sf_sim::FactoryStatus::WaitingForMoney, &name),
            "waiting: credits"
        );
        assert_eq!(
            status_words(sf_sim::FactoryStatus::WaitingForMoney, &name),
            "waiting for credits"
        );
        let view = sf_sim::FactoryView {
            queue: vec![sf_sim::QueueItem {
                kind: sf_sim::Kind(2),
                free: false,
            }],
            front_permille: 100,
            front_ticks: 10,
            status: sf_sim::FactoryStatus::WaitingForMoney,
            rally: None,
            repeat: false,
            front_paid: 0,
        };
        let lines =
            crate::production_view::panel_lines("vehicle factory", Some(&view), None, &name);
        assert_eq!(
            lines[0].brief.as_deref(),
            Some("waiting: credits - vehicle factory")
        );
    }

    /// F3 of the second review: several things selected with a factory among them say that the readout is
    /// the first one's.
    #[test]
    fn several_selected_say_the_readout_is_the_first_factorys() {
        let mut hud = hud_with_minimap();
        hud.ui.record_texts();
        let mut f = one("barracks", Some((300, 300)), None);
        f.tag = Some("first of 3 selected".to_owned());
        f.queue = Some(Queue {
            status: Line::new(Part::Status, "idle", Tone::Plain),
            ..Queue::idle()
        });
        let stats = HudStats {
            selected: 3,
            panel: Some(Panel::One(f)),
            ..sidebar_stats()
        };
        run(&mut hud, (1920, 1080), 1.0, UiInput::default(), stats);
        assert!(slot_words(&hud).iter().any(|w| w == "first of 3 selected"));
    }

    /// The setting "HUD position": on a window wider than 16:9 the HUD stands in the centred frame, or at
    /// the window's edges.
    #[test]
    fn the_hud_position_setting_moves_the_frame_on_a_wide_window() {
        let mut hud = hud_with_minimap();
        run(
            &mut hud,
            (3440, 1440),
            1.0,
            UiInput::default(),
            sidebar_stats(),
        );
        let centred = hud.layout().unwrap().deck.right();
        assert!(centred < 3440.0 - 400.0, "{centred}");
        hud.set_hud_edges(true);
        run(
            &mut hud,
            (3440, 1440),
            1.0,
            UiInput::default(),
            sidebar_stats(),
        );
        let edges = hud.layout().unwrap().deck.right();
        assert!(edges > 3440.0 - 20.0, "{edges}");
        hud.set_hud_edges(false);
        run(
            &mut hud,
            (3440, 1440),
            1.0,
            UiInput::default(),
            sidebar_stats(),
        );
        assert_eq!(hud.layout().unwrap().deck.right(), centred);
        // On a window of 16:9 or narrower the setting changes nothing.
        let mut a = hud_with_minimap();
        run(
            &mut a,
            (1920, 1080),
            1.0,
            UiInput::default(),
            sidebar_stats(),
        );
        let before = a.layout().unwrap().deck;
        a.set_hud_edges(true);
        run(
            &mut a,
            (1920, 1080),
            1.0,
            UiInput::default(),
            sidebar_stats(),
        );
        assert_eq!(a.layout().unwrap().deck, before);
    }

    /// The notice strip speaks the display face, its lines and its verdict in the middle of their strips.
    #[test]
    fn the_notice_strip_is_in_the_display_face() {
        let mut hud = hud_with_minimap();
        hud.ui.record_texts();
        let (line, verdict) = ("REPLAY 4x - 12:40 / 30:00", "The replay is exact");
        let stats = HudStats {
            replay: Some(ReplayHud {
                line: line.to_owned(),
                verdict: Some(VerdictHud {
                    text: verdict.to_owned(),
                    colour: (255, 255, 255, 255),
                    px: 22,
                }),
            }),
            notice_line: Some("Game saved".to_owned()),
            ..HudStats::default()
        };
        run(&mut hud, (1920, 1080), 1.0, UiInput::default(), stats);
        let l = hud.layout().unwrap().clone();
        let plates = hud.ui.boxes_of(&material().notice);
        assert_eq!((plates.len(), plates[0].y), (3, l.notice.y));
        // One under the other, each in the middle of the window's width.
        let gap = f32::from(l.metrics.notice.gap_px);
        for two in plates.windows(2) {
            assert_eq!(two[1].y - two[0].bottom(), gap);
        }
        for (i, (want, px)) in [(line, None), (verdict, Some(22.0)), ("Game saved", None)]
            .into_iter()
            .enumerate()
        {
            let px = px.unwrap_or(f32::from(hud.layout().unwrap().metrics.notice.text_px));
            let (_, at) = hud.ui.texts().find(|(t, _)| *t == want).expect(want);
            let (w, h) = hud.ui.measure_face(sf_ui::Face::Display, want, px, 0.0);
            assert!((at.w - w).abs() < 0.01 && (at.h - h).abs() < 0.01, "{want}");
            assert_ne!(w, hud.ui.measure_px(want, px).0, "the faces differ");
            let plate = plates[i];
            let (dx, dy) = (
                at.center().0 - plate.center().0,
                at.center().1 - plate.center().1,
            );
            assert!(dx.abs() <= 1.0 && dy.abs() <= 0.5, "{want}: {dx}, {dy}");
        }
    }

    /// A HUD with the Meridian pictures and the panel of one `role`.
    fn hud_and_stats_of(role: &str) -> (Hud, HudStats) {
        let mut hud = hud_with_minimap();
        let tint = Color(134, 52, 44, 255);
        let faction = sf_data::units::Faction::Meridian;
        assert_eq!(hud.set_sidebar_pictures_from(assets, faction, tint), None);
        let defs = sf_data::units::UnitDefs::embedded();
        let mut thing = one(role, Some((35, 50)), Some("idle"));
        thing.kind = sf_sim::Kind(defs.kind_of(role).unwrap());
        let stats = HudStats {
            selected: 1,
            panel: Some(Panel::One(thing)),
            ..sidebar_stats()
        };
        (hud, stats)
    }

    /// The large picture of one thing in the last frame, if there is one: its layer (0 for an upright one, which
    /// has a texture of its own), its place and its tint. (A queue's front tile is lower than any of them.)
    fn portrait(hud: &Hud) -> Option<(u8, Rect, [u8; 4])> {
        let l = hud.layout().unwrap();
        let (_, least) = l.metrics.panel.front_px;
        let mut all = pictures_in(hud, l.selection_slot.unwrap());
        all.extend(upright(hud));
        all.retain(|(_, at, _)| at.h > f32::from(least) * l.scale + 1.0);
        assert!(all.len() <= 1, "{all:?}");
        all.pop()
    }

    /// The upright portrait of the last frame.
    fn upright(hud: &Hud) -> Option<(u8, Rect, [u8; 4])> {
        let all = quads_in(hud, window(hud), sf_ui::Texture::Portrait);
        assert!(all.len() <= 1, "{all:?}");
        all.first().copied()
    }

    /// Of a picture in the last frame at `at`: the part of its texture that is shown.
    fn shown_part(hud: &Hud, at: Rect) -> [f32; 4] {
        use sf_ui::Texture::{Picture, Portrait};
        let mut quads = hud.ui.draw_list().vertices.chunks_exact(4);
        let q = quads
            .find(|q| q[0].pos == [at.x, at.y] && matches!(q[0].texture(), Picture | Portrait))
            .unwrap();
        [q[0].uv[0], q[0].uv[1], q[2].uv[0], q[2].uv[1]]
    }

    /// WP11.17m-6: every thing with a picture shows its own portrait, whole in the narrowest slot too: the frame
    /// gets lower with its width, so nothing of a head or a gun is cut away. The texture is written when another
    /// thing is selected and not in between.
    #[test]
    fn a_portrait_is_whole_in_every_slot_and_is_written_once() {
        let (mut hud, _) = hud_and_stats_of("rifleman");
        use sf_data::units::Faction::{Meridian, Veyran};
        for (role, faction) in [
            ("rifleman", Meridian),
            ("demolition_team", Veyran),
            ("heavy_tank", Meridian),
            ("combat_engineer", Veyran),
        ] {
            let (_, mut stats) = hud_and_stats_of(role);
            let Some(Panel::One(thing)) = &mut stats.panel else {
                unreachable!()
            };
            thing.livery.as_mut().unwrap().faction = faction;
            let kind = thing.kind;
            let before = hud.ui.portrait_texture().revision();
            let mut seen = 0;
            for (size, scale) in [
                ((1280, 720), 1.0),
                ((1366, 768), 1.0),
                ((1920, 1080), 1.0),
                ((2560, 1440), 1.5),
            ] {
                let what = format!("{role} {size:?} x{scale}");
                hud.set_user_scale(scale);
                run(&mut hud, size, 1.0, UiInput::default(), stats.clone());
                let Some((_, at, _)) = upright(&hud) else {
                    continue;
                };
                seen += 1;
                let (w, h) = hud.ui.portrait_texture().size();
                let [u0, v0, u1, v1] = shown_part(&hud, at);
                assert!(u1 - u0 >= w as f32 * 0.98, "{what}: {u0}..{u1} of {w}");
                assert!(v1 - v0 >= h as f32 * 0.98, "{what}: {v0}..{v1} of {h}");
                let l = hud.layout().unwrap();
                let least = f32::from(l.metrics.panel.portrait_min_px) * l.scale;
                assert!(at.w >= least.floor(), "{what}: {at:?}");
                assert!(l.selection_slot.unwrap().contains(at.right(), at.bottom()));
            }
            assert!(seen >= 3, "{role}: a portrait at {seen} of the sizes");
            assert_eq!(hud.ui.portrait_texture().revision(), before + 1, "{role}");
            let set = hud.pictures.as_ref().unwrap();
            let layer = set.layer(faction, kind).unwrap();
            let own = hud.ui.portrait_texture().layer(0);
            assert!(own == set.portrait(layer), "{role}: not its own portrait");
        }
    }

    /// Without portraits nothing is lost: the plate shows the picture of the deck in the same frame at its full
    /// height, with the same words.
    #[test]
    fn a_role_without_a_portrait_shows_its_card() {
        let (mut hud, stats) = hud_and_stats_of("rifleman");
        hud.ui.record_texts();
        let mut words = Vec::new();
        for without in [false, true] {
            if without {
                hud.pictures.as_mut().unwrap().drop_portraits();
            }
            run(
                &mut hud,
                (1920, 1080),
                1.0,
                UiInput::default(),
                stats.clone(),
            );
            assert_eq!(upright(&hud).is_none(), without);
            let (_, at, _) = portrait(&hud).expect("a picture");
            assert_eq!((at.w, at.h), (150.0, 202.0), "without: {without}");
            words.push(slot_words(&hud));
        }
        assert_eq!(words[0], words[1]);
    }

    /// A group of these roles, the first the most numerous.
    fn group_of(roles: &[(&str, u32)]) -> HudStats {
        let defs = sf_data::units::UnitDefs::embedded();
        let entries = roles.iter().map(|&(role, count)| Entry {
            kind: sf_sim::Kind(defs.kind_of(role).unwrap()),
            name: role.replace('_', " "),
            count,
            hp: 50 * u64::from(count),
            max_hp: 100 * u64::from(count),
            units: vec![500; count as usize],
        });
        with_buttons(
            Panel::Group(Group {
                total: roles.iter().map(|r| r.1 as usize).sum(),
                entries: entries.collect(),
            }),
            true,
        )
    }

    /// A group has the portrait of its most numerous kind left of the cards while every kind keeps a card and every
    /// button its place; with more kinds the portrait goes, never a card. Nothing of it lies on another.
    #[test]
    fn a_group_has_the_portrait_of_its_largest_kind() {
        let all = [
            ("heavy_tank", 5),
            ("rifleman", 4),
            ("rocket_trooper", 3),
            ("engineer", 2),
            ("scout", 1),
        ];
        let mut with = Vec::new();
        for n in 1..=all.len() {
            let mut counts = [0; 2];
            for (i, dropped) in [false, true].into_iter().enumerate() {
                let (mut hud, _) = hud_and_stats_of("rifleman");
                hud.ui.record_texts();
                if dropped {
                    hud.pictures.as_mut().unwrap().drop_portraits();
                }
                let stats = group_of(&all[..n]);
                run(&mut hud, (1920, 1080), 1.0, UiInput::default(), stats);
                let slot = hud.layout().unwrap().selection_slot.unwrap();
                let inside = |r: &Rect| slot.contains(r.center().0, r.center().1);
                let of = |look| -> Vec<Rect> {
                    let all = hud.ui.boxes_of(look).into_iter();
                    all.filter(inside).collect()
                };
                counts[i] = of(&material().tile).len();
                assert_eq!(of(&material().button).len(), 6, "{n} kinds");
                let Some((_, at, _)) = upright(&hud) else {
                    continue;
                };
                assert!(!dropped);
                with.push(n);
                for r in of(&material().tile).iter().chain(&of(&material().button)) {
                    assert!(at.right() <= r.x, "{n} kinds: {at:?} on {r:?}");
                }
                let (_, header) = texts_in(&hud, slot)
                    .into_iter()
                    .find(|(t, _)| t.ends_with("SELECTED"))
                    .expect("the header");
                assert!(header.x > at.right() && header.right() <= slot.right());
                let set = hud.pictures.as_ref().unwrap();
                let Some(Panel::Group(g)) = &group_of(&all[..n]).panel else {
                    unreachable!()
                };
                let first = g.entries[0].kind;
                let layer = set.layer(sf_data::units::Faction::Meridian, first);
                let own = hud.ui.portrait_texture().layer(0);
                assert!(own == set.portrait(layer.unwrap()), "{n} kinds");
            }
            assert_eq!(counts[0], counts[1], "{n} kinds: a card went");
            assert!(counts[0] >= n.min(3), "{n} kinds: {counts:?}");
        }
        assert_eq!(with, [1, 2, 3], "the groups with a portrait at 1920 x 1080");
    }

    /// Of two kinds that are as many the portrait stays with the one it showed, whichever stands first; it goes to
    /// the other one when that is really more numerous. A group that is selected anew begins with its first kind.
    #[test]
    fn the_portrait_of_a_group_stays_while_the_counts_are_equal() {
        fn shows(hud: &mut Hud, group: &[(&str, u32)], role: &str, what: &str) {
            let stats = group_of(group);
            run(hud, (1920, 1080), 1.0, UiInput::default(), stats);
            assert!(upright(hud).is_some(), "{what}");
            let defs = sf_data::units::UnitDefs::embedded();
            let kind = sf_sim::Kind(defs.kind_of(role).unwrap());
            let set = hud.pictures.as_ref().unwrap();
            let layer = set.layer(sf_data::units::Faction::Meridian, kind).unwrap();
            let own = hud.ui.portrait_texture().layer(0);
            assert!(own == set.portrait(layer), "{what}: not {role}");
        }
        let (mut hud, none) = (hud_and_stats_of("rifleman").0, sidebar_stats());
        let (tank, man) = ("heavy_tank", "rifleman");
        for (one, other) in [(tank, man), (man, tank)] {
            shows(&mut hud, &[(one, 5), (other, 4)], one, "most");
            shows(&mut hud, &[(one, 4), (other, 4)], one, "equal");
            shows(&mut hud, &[(other, 4), (one, 4)], one, "equal, other first");
            shows(&mut hud, &[(other, 4), (one, 3)], other, "really more");
            shows(&mut hud, &[(one, 3), (other, 3)], other, "equal again");
        }
        run(&mut hud, (1920, 1080), 1.0, UiInput::default(), none);
        shows(&mut hud, &[(man, 3), (tank, 3)], man, "selected anew");
    }

    /// The portrait of a group fills its well: as high as the plate has room at every width it may have, never
    /// stretched, cut at its sides alone, and what must be seen of it is in what is left. At 2560 x 1440 and scale 1.5,
    /// where the plate is that of 1280 x 720, there is no room for one beside even one card and the buttons, which are
    /// not made narrower for it: the portrait goes, the cards and the buttons stay. At 1366 x 768 one kind has it, two
    /// have not.
    #[test]
    fn the_portrait_of_a_group_covers_its_well() {
        let kinds = [("rocket_trooper", 5), ("heavy_tank", 3), ("harvester", 1)];
        let (mut seen, mut narrow) = (0, 0);
        for (size, scale) in [
            ((1366, 768), 1.0),
            ((1920, 1080), 1.0),
            ((2560, 1440), 1.0),
            ((2560, 1440), 1.25),
            ((2560, 1440), 1.5),
        ] {
            let mut here = 0;
            for n in 1..=kinds.len() {
                let what = format!("{n} kinds {size:?} x{scale}");
                let (mut hud, _) = hud_and_stats_of("rifleman");
                hud.set_user_scale(scale);
                run(
                    &mut hud,
                    size,
                    1.0,
                    UiInput::default(),
                    group_of(&kinds[..n]),
                );
                let l = hud.layout().unwrap();
                let Some((_, at, _)) = upright(&hud) else {
                    // The least that a portrait and the cards take beside the buttons at their full width.
                    let (p, slot) = (&l.metrics.panel, l.selection_slot.unwrap());
                    let (b, kinds) = (&p.commands, n as u16);
                    let cards = kinds * (p.card_min_px + p.card_gap_px) - p.card_gap_px;
                    let buttons = 3 * b.group_px.0 + 2 * b.gap_px + b.beside_px;
                    let face = p.portrait_min_px + p.portrait_gap_px;
                    let least = 2 * (p.pad_px + p.side_px) + face + cards + buttons;
                    let room = slot.w / l.scale;
                    assert!(room < f32::from(least), "{what}: {room} of {least}");
                    if (n, scale) == (1, 1.5) {
                        assert_eq!((room.round(), least), (264.0, 303), "{what}");
                    }
                    let of = |look| hud.ui.boxes_of(look).into_iter();
                    let inside = |r: &Rect| slot.contains(r.center().0, r.center().1);
                    assert_eq!(of(&material().button).filter(inside).count(), 6, "{what}");
                    let cards = of(&material().tile).filter(inside).count();
                    // Of three kinds on the narrowest plate one card and what stands for the rest.
                    assert!(cards >= [1, 2, 1][n - 1], "{what}: {cards} cards");
                    continue;
                };
                here += 1;
                let high = (f32::from(l.metrics.panel.portrait_px.1) * l.scale).round();
                assert!((at.h - high).abs() <= 1.0, "{what}: {at:?} of {high}");
                let wells = hud.ui.boxes_of(&material().well);
                assert!(wells.contains(&at), "{what}: {at:?} in {wells:?}");
                let (w, h) = hud.ui.portrait_texture().size();
                let [u0, v0, u1, v1] = shown_part(&hud, at);
                let (tw, th) = (u1 - u0, v1 - v0);
                assert!((at.w / tw - at.h / th).abs() < 0.02, "{what}: stretched");
                assert!(th >= h as f32 * 0.98, "{what}: {th} of {h}");
                narrow += usize::from(tw < w as f32 * 0.9);
                let set = hud.pictures.as_ref().unwrap();
                let defs = sf_data::units::UnitDefs::embedded();
                let kind = sf_sim::Kind(defs.kind_of(kinds[0].0).unwrap());
                let layer = set.layer(sf_data::units::Faction::Meridian, kind).unwrap();
                let focus = set.portrait_focus(layer) * w as f32;
                // In the middle of what is shown, or as near to it as the picture's side lets it.
                let near = (focus - (u0 + u1) * 0.5).abs() < 1.0;
                let side = u0 == 0.0 || (u1 - w as f32).abs() < 0.01;
                assert!(near || side, "{what}: {focus} in {u0}..{u1}");
                assert!((u0..u1).contains(&focus), "{what}: {focus} in {u0}..{u1}");
            }
            assert_eq!(here > 0, scale < 1.5, "portraits at {size:?} x{scale}");
            assert!(size != (1366, 768) || here == 1, "{here} at {size:?}");
            seen += here;
        }
        assert!(seen >= 6 && narrow >= 1, "{seen} seen, {narrow} narrow");
    }

    /// A card has a pip for each unit, up to eight: as wide as the bar together, higher and in another colour for a
    /// healthier one; equal ones are one box in parts. More units have one bar for all of them.
    #[test]
    fn a_card_has_a_pip_for_each_unit() {
        let m = material();
        let shot = |units: Vec<u16>| {
            let mut hud = hud_with_minimap();
            let entry = Entry {
                kind: sf_sim::Kind(1),
                name: "tank".to_owned(),
                count: units.len() as u32,
                hp: units.iter().map(|&u| u64::from(u)).sum(),
                max_hp: 1000 * units.len() as u64,
                units,
            };
            let stats = HudStats {
                selected: 2,
                panel: Some(Panel::Group(Group {
                    total: 2,
                    entries: vec![entry],
                })),
                ..sidebar_stats()
            };
            run(&mut hud, (1920, 1080), 1.0, UiInput::default(), stats);
            let slot = hud.layout().unwrap().selection_slot.unwrap();
            [&m.bar_bed, &m.bar_good, &m.bar_mid, &m.bar_low].map(|look| {
                let all = hud.ui.boxes_of(look).into_iter();
                all.filter(|r| slot.contains(r.x, r.y)).collect::<Vec<_>>()
            })
        };
        let [bed, good, mid, low] = shot(vec![1000, 700, 600, 599, 100]);
        assert_eq!([bed.len(), good.len(), mid.len(), low.len()], [1; 4]);
        let (bed, one) = (bed[0], bed[0].w / 5.0);
        assert_eq!(bed.h, 8.0);
        for (r, first, n, h) in [
            (good[0], 0, 3, 8.0),
            (mid[0], 3, 1, 5.0),
            (low[0], 4, 1, 3.0),
        ] {
            assert!((r.x - bed.x - first as f32 * one).abs() < 0.1, "{r:?}");
            assert!((r.w - n as f32 * one).abs() < 0.1, "{r:?}");
            assert_eq!((r.h, r.bottom()), (h, bed.bottom()));
        }
        // Eight have pips, nine one bar at their mean.
        let [_, good, _, low] = shot([vec![1000; 7], vec![10]].concat());
        assert_eq!((good.len(), low.len()), (1, 1));
        let [bed, good, _, low] = shot([vec![1000; 8], vec![10]].concat());
        assert_eq!((good.len(), low.len(), bed[0].h), (1, 0, 6.0));
        assert!((good[0].w / bed[0].w - 0.89).abs() < 0.02, "{good:?}");
    }

    /// Whatever stands in the slot, no text leaves the plate: each begins and ends inside its margins, at
    /// the sizes whose slots differ, with the picture and without it. The name is whole, and beside a picture
    /// every row is: the picture goes before a word does.
    #[test]
    fn no_text_of_the_panel_leaves_the_plate() {
        let mut with_picture = 0;
        for (size, scale) in [
            ((1280, 720), 1.0),
            ((1366, 768), 1.0),
            ((1920, 1080), 1.0),
            ((2560, 1440), 2.0),
            ((1280, 720), 2.0),
        ] {
            for (role, queued, state) in [
                ("barracks", Some(0), None),
                ("vehicle_factory", Some(0), None),
                ("vehicle_factory", Some(1), None),
                ("vehicle_factory", Some(5), None),
                ("scout", None, Some("idle")),
                ("combat_engineer", None, Some("idle")),
                ("radar", None, Some("under construction 42%")),
                (
                    "radar",
                    None,
                    Some("under construction 42%, waiting for credits"),
                ),
                ("radar", None, Some("under construction 42%, low power")),
            ] {
                for (next, rally) in [(false, false), (true, false), (true, true)] {
                    let what = format!(
                        "{role} {queued:?} {state:?} {size:?} x{scale}, next {next}, rally {rally}"
                    );
                    let (mut hud, mut stats) = hud_and_stats_of(role);
                    let name = role.replace('_', " ");
                    if let Some(Panel::One(thing)) = &mut stats.panel {
                        thing.name = name.clone();
                        thing.health = Some((700, 700));
                        thing.state = state.map(str::to_owned);
                        if let Some(n) = queued {
                            let mut queue = match factory(n) {
                                Panel::One(made) if n > 0 => made.queue.unwrap(),
                                _ => Queue::idle(),
                            };
                            queue.rally = rally;
                            let next = next.then_some(("harvester", 1400, 300));
                            let lines =
                                crate::production_view::factory_lines(&name, None, &queue, next);
                            stats.production = lines;
                            thing.queue = Some(queue);
                        }
                    }
                    hud.ui.record_texts();
                    hud.set_user_scale(scale);
                    run(&mut hud, size, 1.0, UiInput::default(), stats);
                    let l = hud.layout().unwrap().clone();
                    let slot = l.selection_slot.unwrap();
                    let pad = f32::from(l.metrics.panel.pad_px) * l.scale - 1.0;
                    let texts: Vec<_> = hud
                        .ui
                        .texts()
                        .filter(|(_, b)| {
                            b.x < slot.right()
                                && b.right() > slot.x
                                && b.y < slot.bottom()
                                && b.bottom() > slot.y
                        })
                        .collect();
                    assert!(texts.len() >= 2, "{what}: {texts:?}");
                    for (text, b) in &texts {
                        assert!(
                            b.x >= slot.x + pad && b.right() <= slot.right() - pad,
                            "{what}: {text} at {b:?} leaves {slot:?}"
                        );
                        assert!(b.bottom() <= slot.bottom(), "{what}: {text} at {b:?}");
                    }
                    // At 1280 x 720 and scale 2 the text readout stands, whose short status cuts the name.
                    let whole = texts.iter().any(|(t, _)| t.to_lowercase().contains(&name));
                    assert!(
                        whole || (size, scale) == ((1280, 720), 2.0),
                        "{what}: {texts:?}"
                    );
                    if state.is_some_and(|s| s.contains("42%")) && whole {
                        let said = texts.iter().any(|(t, _)| t.contains("42%"));
                        assert!(said, "{what}: {texts:?}");
                    }
                    if portrait(&hud).is_some() {
                        with_picture += 1;
                        let cut = texts.iter().any(|(t, _)| t.ends_with("..."));
                        assert!(!cut, "{what}: {texts:?}");
                    }
                }
            }
        }
        assert!(with_picture >= 90, "{with_picture} of 135 have a picture");
    }

    /// The known rest of WP11.17i: at 1366 x 768 the picture beside a long name cost the price of the next
    /// unit. The price stands at every size, with the picture beside it.
    #[test]
    fn the_picture_does_not_grow_at_the_cost_of_the_price() {
        for size in [(1280, 720), (1366, 768), (1920, 1080)] {
            for (role, next, price) in [
                ("barracks", "combat engineer", 500),
                ("vehicle_factory", "amphibious transport", 1400),
            ] {
                let (mut hud, mut stats) = hud_and_stats_of(role);
                if let (Some(Panel::One(thing)), Panel::One(made)) = (&mut stats.panel, factory(3))
                {
                    (thing.state, thing.health) = (None, Some((700, 700)));
                    let mut queue = made.queue.unwrap();
                    queue.rally = true;
                    let next = Some((next, price, 100));
                    stats.production =
                        crate::production_view::factory_lines(role, None, &queue, next);
                    thing.queue = Some(queue);
                }
                hud.ui.record_texts();
                run(&mut hud, size, 1.0, UiInput::default(), stats);
                let words = slot_words(&hud).join("|");
                let what = format!("{role} {size:?}: {words}");
                assert!(words.contains(&format!("next: {next} ({price}")), "{what}");
                assert!(
                    words.contains("credits") && words.contains("rally"),
                    "{what}"
                );
                // On the narrowest slot the picture gives way first.
                assert!(portrait(&hud).is_some() || size.0 == 1280, "{what}");
                let whole = words.contains(&format!("({price} credits, 5 s)"));
                assert!(whole || size != (1920, 1080), "{what}");
            }
        }
    }

    /// `hud.md`: the picture gives way before the name. Every role of both factions has its whole name on
    /// the narrowest slot, with few and with many hit points; some have a picture beside it.
    #[test]
    fn every_name_is_whole_and_the_picture_gives_way_first() {
        use sf_data::units::Faction;
        let defs = sf_data::units::UnitDefs::embedded();
        let (mut hud, stats) = hud_and_stats_of("rifleman");
        hud.ui.record_texts();
        let (mut with, mut without) = (0, 0);
        for faction in [Faction::Meridian, Faction::Veyran] {
            for def in defs
                .units()
                .iter()
                .filter(|d| d.factions.contains(&faction))
            {
                for health in [(50, 50), (1800, 1800)] {
                    let mut stats = stats.clone();
                    let name = def.id.replace('_', " ");
                    if let Some(Panel::One(thing)) = &mut stats.panel {
                        thing.kind = sf_sim::Kind(def.kind);
                        thing.name = name.clone();
                        thing.health = Some(health);
                        thing.livery.as_mut().unwrap().faction = faction;
                    }
                    run(&mut hud, (1280, 720), 1.0, UiInput::default(), stats);
                    let words = slot_words(&hud);
                    assert!(words.contains(&name), "{name} {health:?}: {words:?}");
                    match portrait(&hud) {
                        None => without += 1,
                        Some(_) => with += 1,
                    }
                }
            }
        }
        // Without one: a role that has no picture, and a long name on this slot of 264 px.
        assert!(with > 70 && without < 28, "{with} with, {without} without");
    }

    /// An inspected enemy is shown as its own faction's model in its own colour, a role that only the enemy
    /// has too: the layer is that of its master file.
    #[test]
    fn an_inspected_enemy_has_its_own_factions_picture_in_its_own_colour() {
        let defs = sf_data::units::UnitDefs::embedded();
        let blue = Color(40, 80, 200, 255);
        for role in ["rifleman", "medic"] {
            let (mut hud, mut stats) = hud_and_stats_of("rifleman");
            (stats.selected, stats.inspecting) = (0, true);
            if let Some(Panel::One(thing)) = &mut stats.panel {
                thing.kind = sf_sim::Kind(defs.kind_of(role).unwrap());
                thing.livery = Some(Livery {
                    faction: sf_data::units::Faction::Veyran,
                    tint: blue,
                });
            }
            run(&mut hud, (1920, 1080), 1.0, UiInput::default(), stats);
            let (_, _, tint) = upright(&hud).expect(role);
            assert_eq!(tint, [40, 80, 200, 255], "{role}: the team area");
            let file = format!("ui/pictures/{role}_veyran_225x303.png");
            let master = sf_render::image::read_png(&assets().join(file)).unwrap();
            let ground = material().tile.paint[0].1;
            let want = crate::sidebar_pictures::layer_of(&master.pixels, ground);
            let got = hud.ui.portrait_texture().layer(0).unwrap();
            assert!(got == want, "{role}: not the Veyran master");
        }
    }

    /// A thing without a picture has a plate without a hole: no picture, and its name at the plate's margin.
    /// That is a role without one, a thing of the neutral owner (of a role both factions have a picture of:
    /// it is not shown as ours) and one of an owner without a seat.
    #[test]
    fn a_thing_without_a_picture_has_a_clean_plate() {
        let (mut hud, stats) = hud_and_stats_of("construction_center");
        let (_, mut neutral) = hud_and_stats_of("rifleman");
        let mut nobodys = neutral.clone();
        if let Some(Panel::One(thing)) = &mut neutral.panel {
            thing.livery.as_mut().unwrap().faction = sf_data::units::Faction::Neutral;
        }
        if let Some(Panel::One(thing)) = &mut nobodys.panel {
            thing.livery = None;
        }
        hud.ui.record_texts();
        for (stats, name) in [
            (stats, "CONSTRUCTION_CENTER"),
            (neutral, "RIFLEMAN"),
            (nobodys, "RIFLEMAN"),
        ] {
            run(&mut hud, (1920, 1080), 1.0, UiInput::default(), stats);
            assert!(portrait(&hud).is_none());
            let slot = hud.layout().unwrap().selection_slot.unwrap();
            let texts = texts_in(&hud, slot);
            let (_, at) = texts
                .iter()
                .find(|(t, _)| t == name)
                .unwrap_or_else(|| panic!("{texts:?}"));
            assert_eq!(at.x, slot.x + 9.0);
        }
    }

    /// What the selection panel costs per frame (WP11.17i part two): the whole HUD frame with a barracks with
    /// a queue selected, less the same frame with nothing selected, and the panel's words alone. The
    /// pictures stand in their array from the start, as in the game.
    #[test]
    #[ignore = "a measurement, run by hand: cargo test --release -p sf_game --lib the_cost_of_the_selection_panel_per_frame -- --ignored --nocapture"]
    fn the_cost_of_the_selection_panel_per_frame() {
        const FRAMES: u32 = 4000;
        let me = sf_sim::PlayerId(0);
        let defs = sf_data::units::UnitDefs::embedded();
        let kind = |id: &str| sf_sim::Kind(defs.kind_of(id).unwrap());
        let file = assets().join("scenarios/match.ron");
        let scenario = sf_headless::scenario::Scenario::load(&file).unwrap();
        let mut world = scenario.build_world().unwrap();
        while world.tick().0 < 740 {
            world.step();
        }
        let barracks = {
            let mut views = world.snapshot().iter();
            let own = views.find(|v| v.owner == me && v.kind == kind("barracks"));
            own.expect("the barracks stands at tick 740").id
        };
        for _ in 0..5 {
            let command = sf_sim::Command::QueueUnit {
                factory: barracks,
                kind: kind("rifleman"),
            };
            world.schedule(world.tick(), me, command).unwrap();
        }
        world.step();
        world.step();
        let snap = SimSnapshot::capture(&world);
        let mut selection = crate::selection::Selection::new(me);
        selection.click(&snap, Some(barracks), false);
        let words = &hud_layout::shipped_look().words;
        let (faction, tint) = (sf_data::units::Faction::Meridian, Color(191, 47, 47, 255));
        let livery = |_| Some(Livery { faction, tint });
        let name = |k: sf_sim::Kind| {
            let def = defs.units().iter().find(|d| d.kind == k.0);
            def.map_or(String::new(), |d| d.id.replace('_', " "))
        };
        let bindings = sf_engine::Bindings::builtin();
        let made = || {
            let panel = crate::selection_panel::build(&snap, &selection, words, &name, &livery);
            let Some(Panel::One(one)) = &panel else {
                panic!("the barracks: {panel:?}")
            };
            let queue = one.queue.as_ref().unwrap();
            assert!(queue.tiles.len() >= 5);
            let next = Some(("rifleman", 100, 60));
            let lines = crate::production_view::factory_lines(&one.name, None, queue, next);
            (panel, lines)
        };
        let mut hud = hud_with_minimap();
        assert_eq!(hud.set_sidebar_pictures_from(assets, faction, tint), None);
        let mean = |f: &mut dyn FnMut()| {
            let t = std::time::Instant::now();
            (0..FRAMES).for_each(|_| f());
            t.elapsed().as_nanos() as f64 / f64::from(FRAMES) / 1000.0
        };
        let base = HudStats {
            alert: Some("Low power".to_owned()),
            ..full_stats()
        };
        // Not through `run`: that makes a snapshot of its own each time, which costs far more than the HUD.
        let config = CameraConfig {
            map_size: DVec2::new(64.0, 64.0),
            ..CameraConfig::default()
        };
        let mut camera = Camera::new(config, 1920, 1080);
        let ghosts = GhostBook::new();
        for round in 0..3 {
            let words_us = mean(&mut || {
                std::hint::black_box(made());
            });
            let mut frame = |selected: bool, buttons: bool| {
                let us = mean(&mut || {
                    let (panel, production) = match selected {
                        true => made(),
                        false => (None, Vec::new()),
                    };
                    let stats = HudStats {
                        selected: u32::from(selected),
                        panel,
                        production,
                        commands: buttons
                            .then(|| {
                                crate::command_bar::build(&snap, &selection, 3, None, &bindings)
                            })
                            .flatten(),
                        ..base.clone()
                    };
                    let (input, size) = (UiInput::default(), (1920, 1080));
                    hud.frame_from(input, size, 1.0, &mut camera, &snap, &ghosts, stats, None);
                });
                (us, hud.ui.draw_list().quad_count())
            };
            let ((without, q0), (with, q1)) = (frame(false, false), frame(true, false));
            let (full, q2) = frame(true, true);
            println!(
                "round {round}: with the command buttons {full:.1} us; quads {q0}, {q1}, {q2}"
            );
            println!(
                "round {round}: HUD frame without a selection {without:.1} us, with {with:.1} us, \
                 panel {:.1} us of which its words {words_us:.1} us",
                with - without
            );
        }
        assert!(portrait(&hud).is_some(), "the panel was drawn");
    }

    /// The large picture is never stretched: the part of the layer it shows has the shape of its frame.
    #[test]
    fn the_portrait_keeps_its_shape() {
        for role in ["rifleman", "barracks"] {
            for (size, scale) in [((1280, 720), 1.0), ((1920, 1080), 1.0), ((2560, 1440), 1.5)] {
                let what = format!("{role} {size:?} x{scale}");
                let (mut hud, stats) = hud_and_stats_of(role);
                hud.set_user_scale(scale);
                run(&mut hud, size, 1.0, UiInput::default(), stats);
                let (_, at, _) = portrait(&hud).expect(&what);
                let [u0, v0, u1, v1] = shown_part(&hud, at);
                let (tw, th) = (u1 - u0, v1 - v0);
                assert!((at.w / tw - at.h / th).abs() < 0.02, "{what}: {tw} x {th}");
                assert_eq!((at.x.fract(), at.y.fract()), (0.0, 0.0), "{what}");
            }
        }
    }

    /// `--no-hud`: nothing but the menu is built: no text, no pointer taken, no deck action, and the whole
    /// window is the play rectangle.
    #[test]
    fn no_hud_draws_nothing_but_the_menu() {
        let mut hud = hud_with_minimap();
        hud.ui.record_texts();
        hud.set_hidden(true);
        let stats = HudStats {
            selected: 1,
            production: foot_lines(),
            panel: Some(factory(3)),
            build_line: Some("Power plant: choose a place".to_owned()),
            notice_line: Some("Game saved".to_owned()),
            mission_lines: vec!["Hold the bridge".to_owned()],
            ..sidebar_stats()
        };
        let on_tile = UiInput {
            cursor: Some((1450.0, 940.0)),
            pressed: [true, false, false],
            down: [true, false, false],
            ..UiInput::default()
        };
        run(&mut hud, (1920, 1080), 1.0, on_tile, stats.clone());
        assert_eq!(
            hud.ui.texts().count(),
            0,
            "{:?}",
            hud.ui.texts().collect::<Vec<_>>()
        );
        assert!(!hud.pointer_over_ui());
        assert!(hud.take_sidebar_actions().is_empty());
        assert_eq!(
            hud.layout().unwrap().play,
            Rect::new(0.0, 0.0, 1920.0, 1080.0)
        );
        // A camera move lands in the middle of the window too, deck or not (the runner says there is one).
        let target = DVec2::new(130.0, 120.0);
        let config = CameraConfig {
            map_size: DVec2::new(256.0, 256.0),
            ..CameraConfig::default()
        };
        let mut camera = Camera::new(config, 1920, 1080);
        hud.centre_camera(&mut camera, target, (1920, 1080), 1.0, true);
        let middle = camera.ground_point(DVec2::new(960.0, 540.0)).unwrap();
        assert!((middle - target).length() < 1.0e-6, "{middle:?}");
        // Shown again, the same stats draw a deck.
        hud.set_hidden(false);
        run(&mut hud, (1920, 1080), 1.0, UiInput::default(), stats);
        assert!(hud.ui.texts().count() > 10);
    }
}
