//! The demo HUD (WP1.12): a top bar with a label and a button, and the
//! minimap bottom-right. No gameplay; it only exercises `sf_ui` (anchors,
//! text, buttons, input consumption, minimap click and field-of-view frame).
//!
//! Frame order in `main.rs`: [`Hud::frame`] builds the UI from this frame's
//! input and may move the camera (minimap click); the camera then asks
//! [`Hud::wheel_consumed`] and [`Hud::middle_captured`] so a press, drag or
//! wheel that belongs to the UI never reaches it; [`Hud::draw`] renders the
//! scene with the UI on top.
//!
//! The HUD keeps 6 logical pixels from the window edges: the engine's
//! screen-edge scrolling (4 px band, `input.ron`) would otherwise pan the
//! camera while the cursor rests on the minimap's outer pixels.

use std::path::Path;

use crate::sim_snapshot::SimSnapshot;
use sf_data::map::Map;
use sf_engine::Context;
use sf_engine::winit::event::MouseButton as WinitButton;
use sf_math::render_bridge::vec2_cells_to_metres;
use sf_render::camera::DVec2;
use sf_render::{Camera, RenderError, Renderer};
use sf_ui::{Anchor, Color, Minimap, MouseButton, Ui, UiConfig, UiInput, UiRenderer, fov_polygon};

use crate::menu::{Item, Menu};

/// Longest side of the baked minimap image in pixels.
const MINIMAP_BAKE_SIDE: u32 = 256;
/// Rows the game's UI atlas is given up front (WP11.17g): with the fixed width 1024 a square of
/// 4 MiB that holds the glyphs, the skin, the cursors, both factions' build pictures and the
/// minimap's slot. An engine constant (a texture size, not a look); pinned by
/// `the_game_ui_reserves_1024_square`.
const ATLAS_ROWS: u32 = 1024;
/// Margin to the window edges and the minimap size, logical pixels.
const EDGE: f32 = 6.0;
const MINIMAP_SIZE: f32 = 200.0;
/// The width of the top bar and of the line under it, logical pixels, and the least it is narrowed to.
const TOP_BAR_WIDTH: f32 = 520.0;
const TOP_BAR_LEAST: f32 = 300.0;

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

/// The width of the top bar in logical pixels for a window `screen_px` wide at UI `scale`. The bar is
/// centred; with the sidebar on the right edge (WP11.1) it is narrowed so that it does not reach over
/// the column at a larger UI scale (WP11.5a: at 150 % in a 1280-pixel window the "Dots" button lay on
/// the credits). Unchanged where it fitted before.
fn top_bar_width(screen_px: f32, scale: f32, sidebar: bool) -> f32 {
    if !sidebar {
        return TOP_BAR_WIDTH;
    }
    let look = crate::sidebar_view::shipped_look();
    let reserved = f32::from(look.width_px) + 2.0 * f32::from(look.margin_px);
    let room = screen_px / scale - 2.0 * reserved;
    TOP_BAR_WIDTH.min(room.max(TOP_BAR_LEAST))
}

/// Colors of the four players' unit dots (same order as the unit styles).
const OWNER_DOTS: [Color; 4] = [
    Color(230, 70, 60, 255),
    Color(70, 130, 240, 255),
    Color(240, 210, 70, 255),
    Color(80, 210, 110, 255),
];

/// What a replay shows under the top bar (WP13.2b): its line, and once it has ended the verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayHud {
    /// "REPLAY 4x (3.6x) · 12:40 / 30:00 · tick 15200 · view: player 0".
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

/// Numbers shown in the top bar.
#[derive(Clone, Debug, Default)]
pub struct HudStats {
    pub fps: u32,
    pub units: u32,
    /// Own units selected (WP3.3).
    pub selected: u32,
    /// A unit of someone else is being inspected (and nothing of ours is
    /// selected).
    pub inspecting: bool,
    pub tick: u64,
    /// A second line under the top bar: what is being built and whether the ghost's place is
    /// allowed (WP6.2). Nothing while no structure is chosen.
    pub build_line: Option<String>,
    /// A line for what a save or a load did, under the build line (or straight under the top bar): "Game
    /// saved", or why it was refused (WP13.3a). It goes away by itself (`saves.notice_ms`).
    pub notice_line: Option<String>,
    /// The credits of the local player and whether a build waits for them (WP7.4); `None` in a
    /// world without money rules.
    pub money: Option<crate::money_view::MoneyHud>,
    /// The queue readout of the selected factory (WP6.5); empty when none is selected.
    pub production: Vec<(String, crate::production_view::Tone)>,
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
    /// The edge-scroll band of `input.ron`, in physical pixels: the sidebar keeps out of it.
    edge_band: f32,
    /// `ui.ron` as it is on disk; the UI runs with its scale times [`Hud::set_user_scale`] (WP11.5a).
    base_config: UiConfig,
    user_scale: f32,
    /// The dots of the minimap in the player's own set of colours (WP11.5a); `None` = [`OWNER_DOTS`].
    dots: Option<Vec<Color>>,
    /// What the menu's clicks asked for in the last frame; the runner takes them.
    menu_actions: Vec<Item>,
    /// The build pictures packed into the atlas so far, one set per faction (WP11.17h).
    pictures: Vec<crate::sidebar_pictures::TilePictures>,
    /// Factions whose pictures could not be loaded (said once; their coloured tiles stay).
    pictures_failed: Vec<sf_data::units::Faction>,
    /// The set the sidebar draws (an index of `pictures`) and the tint of its team area.
    active_pictures: Option<(usize, Color)>,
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

impl Hud {
    pub fn new(assets: &Path) -> Self {
        let base_config = load_config(assets);
        let mut ui = Ui::new(base_config.clone());
        // One 1024 x 1024 atlas for the whole HUD from the start (WP11.17g), the minimap's slot
        // taken first: the atlas never grows during a match, so its texture is made once.
        ui.reserve_atlas_height(ATLAS_ROWS);
        ui.reserve_minimap(MINIMAP_BAKE_SIDE);
        Self {
            ui,
            gpu: None,
            minimap: None,
            show_dots: true,
            sidebar: crate::sidebar_view::SidebarState::default(),
            sidebar_actions: Vec::new(),
            edge_band: load_edge_band(assets),
            base_config,
            user_scale: 1.0,
            dots: None,
            menu_actions: Vec::new(),
            pictures: Vec::new(),
            pictures_failed: Vec::new(),
            active_pictures: None,
        }
    }

    /// The sidebar shows the build pictures of `faction` (WP11.17h), their team area tinted `tint`.
    /// The first call for a faction packs its pictures into the UI atlas (read from the asset
    /// root); later calls only choose. A faction whose pictures cannot be read keeps the coloured
    /// tiles, said once on stderr.
    pub fn set_sidebar_pictures(&mut self, faction: sf_data::units::Faction, tint: Color) {
        let root = || sf_engine::AssetRoot::resolve().root().to_path_buf();
        if let Some(e) = self.set_sidebar_pictures_from(root, faction, tint) {
            eprintln!("sf_game: build pictures of {faction:?}: {e}; the coloured tiles stay");
        }
    }

    /// [`Hud::set_sidebar_pictures`] with the asset root `assets` (asked for only when a faction's
    /// pictures are read). Returns the error to report: on the first failed read of a faction only,
    /// later calls for it choose the coloured tiles without reading again.
    pub fn set_sidebar_pictures_from(
        &mut self,
        assets: impl FnOnce() -> std::path::PathBuf,
        faction: sf_data::units::Faction,
        tint: Color,
    ) -> Option<String> {
        let mut report = None;
        let at = match self.pictures.iter().position(|p| p.faction() == faction) {
            Some(i) => Some(i),
            None if self.pictures_failed.contains(&faction) => None,
            None => {
                let defs = sf_data::units::UnitDefs::embedded();
                match crate::sidebar_pictures::TilePictures::load(
                    &assets(),
                    &defs,
                    faction,
                    self.ui.atlas_mut(),
                ) {
                    Ok(set) => {
                        self.pictures.push(set);
                        Some(self.pictures.len() - 1)
                    }
                    Err(e) => {
                        report = Some(e);
                        self.pictures_failed.push(faction);
                        None
                    }
                }
            }
        };
        self.active_pictures = at.map(|i| (i, tint));
        report
    }

    /// The build pictures the sidebar draws now, if any.
    pub fn sidebar_pictures(&self) -> Option<crate::sidebar_pictures::Pictures<'_>> {
        self.active_pictures.and_then(|(i, tint)| {
            self.pictures
                .get(i)
                .map(|set| crate::sidebar_pictures::Pictures { set, tint })
        })
    }

    /// Re-read `ui.ron` (hot reload).
    pub fn reload_config(&mut self, assets: &Path) {
        self.base_config = load_config(assets);
        self.apply_config();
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

    /// The colour of a player's dot on the minimap: the player's own set, else the standard one.
    fn dot_color(dots: &Option<Vec<Color>>, owner: u8) -> Color {
        match dots {
            Some(dots) => dots[usize::from(owner) % dots.len()],
            None => OWNER_DOTS[usize::from(owner) % OWNER_DOTS.len()],
        }
    }

    /// The colour of a player's dot now (tests read it).
    pub fn owner_dot(&self, owner: u8) -> Color {
        Self::dot_color(&self.dots, owner)
    }

    /// Bake the minimap again, for another map (a new scene, WP11.5a).
    pub fn rebake_minimap(&mut self, renderer: &Renderer, map: &Map) {
        if self.gpu.is_some() {
            let minimap = Minimap::bake(map, MINIMAP_BAKE_SIDE);
            self.set_minimap_image(&minimap);
            self.minimap = Some(minimap);
        } else {
            self.attach(renderer, map);
        }
    }

    /// What the menu's clicks of the last frame asked for; taken once.
    pub fn take_menu_actions(&mut self) -> Vec<Item> {
        std::mem::take(&mut self.menu_actions)
    }

    /// Create the GPU side and bake the minimap of `map`.
    pub fn attach(&mut self, renderer: &Renderer, map: &Map) {
        let gpu = &renderer.gpu();
        let ui_gpu = UiRenderer::new(&gpu.device, renderer.color_format());
        let minimap = Minimap::bake(map, MINIMAP_BAKE_SIDE);
        self.set_minimap_image(&minimap);
        self.gpu = Some(ui_gpu);
        self.minimap = Some(minimap);
    }

    /// Write the minimap image into its atlas slot (WP11.17g: the renderer uploads only that slot;
    /// there is no minimap texture). A full atlas is said once on the error stream; the minimap
    /// then shows only its bed, the dots and the frame.
    fn set_minimap_image(&mut self, minimap: &Minimap) {
        if !self.ui.set_minimap_image(minimap.image()) {
            eprintln!("sf_game: the UI atlas has no room for the minimap image");
        }
    }

    /// Repaint single cells of the minimap (the ore a cell still holds, WP7.1) and upload the
    /// image again if any pixel changed.
    pub fn paint_minimap(&mut self, renderer: &Renderer, map: &Map, cells: &[(u32, u32, [u8; 3])]) {
        let _ = renderer; // Kept for the call sites; the upload happens in `Hud::draw` (WP11.17g).
        if let (Some(minimap), Some(_)) = (&mut self.minimap, &self.gpu)
            && minimap.paint_cells(map, cells) > 0
            && !self.ui.set_minimap_image(minimap.image())
        {
            eprintln!("sf_game: the UI atlas has no room for the minimap image");
        }
    }

    /// Lays the fog of war over the minimap, or takes it off (`None`), and uploads the image when it
    /// changed (WP8.4). Call when the snapshot's fog version changed, not every frame.
    pub fn set_minimap_fog(
        &mut self,
        renderer: &Renderer,
        map: &Map,
        fog: Option<(&[u8], sf_ui::MinimapFog)>,
    ) {
        let _ = renderer; // Kept for the call sites; the upload happens in `Hud::draw` (WP11.17g).
        if let (Some(minimap), Some(_)) = (&mut self.minimap, &self.gpu)
            && minimap.set_fog(map, fog)
            && !self.ui.set_minimap_image(minimap.image())
        {
            eprintln!("sf_game: the UI atlas has no room for the minimap image");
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
        let ui = &mut self.ui;
        // With a menu open the game's panels are built blind (the input they get sees nothing).
        let input =
            crate::menu_view::begin_frame(ui, real, (width, height), scale_factor, menu.is_some());

        // Top bar: a label and a button.
        let bar_width = top_bar_width(width as f32, ui.scale(), stats.sidebar.is_some());
        let bar = ui.panel(Anchor::Top, (0.0, EDGE), (bar_width, 32.0));
        let text = ui.theme().text.body;
        ui.text_in(
            bar,
            Anchor::Left,
            (12.0, 0.0),
            &format!(
                "{} fps   {} units   {}   tick {}",
                stats.fps,
                stats.units,
                if stats.inspecting {
                    "inspecting".to_owned()
                } else {
                    format!("{} selected", stats.selected)
                },
                stats.tick
            ),
            text,
        );
        // The lines under the top bar, each one strip further down: the replay's line and verdict (WP13.2b), what is
        // being built (WP6.2), and what a save or a load did (WP13.3a).
        // The height of a line and the gap between two are `menu_look.ron` (`replay.strip_height`, `strip_gap`).
        let look = &crate::menu_look::MenuLook::embedded().replay;
        let (strip_h, strip_gap) = (f32::from(look.strip_height), f32::from(look.strip_gap));
        let mut below = 0.0;
        let mut strip = |ui: &mut Ui, width: f32| {
            let at = ui.panel(
                Anchor::Top,
                (0.0, EDGE + 32.0 + 4.0 + below),
                (width, strip_h),
            );
            below += strip_h + strip_gap;
            at
        };
        if let Some(replay) = &stats.replay {
            let at = strip(ui, bar_width);
            ui.text_in(at, Anchor::Left, (12.0, 0.0), &replay.line, text);
            if let Some(v) = &replay.verdict {
                // The strip is as wide as the sentence needs, and the sentence is made smaller when even the whole
                // window is too narrow for it.
                let scale = ui.scale();
                let pad = f32::from(look.verdict_pad);
                let px0 = f32::from(v.px) * scale;
                let (text_w, _) = ui.measure_px(&v.text, px0);
                let (px, width) = verdict_fit(text_w, px0, scale, pad, bar_width, ui.screen().w);
                let pad = pad * scale;
                let at = strip(ui, width);
                let (_, text_h) = ui.measure_px(&v.text, px);
                ui.text_px_at(
                    at.x + pad,
                    at.y + (at.h - text_h) * 0.5,
                    &v.text,
                    px,
                    Color(v.colour.0, v.colour.1, v.colour.2, v.colour.3),
                );
            }
        }
        if let Some(line) = &stats.build_line {
            let at = strip(ui, bar_width);
            ui.text_in(at, Anchor::Left, (12.0, 0.0), line, text);
        }
        if let Some(line) = &stats.notice_line {
            let at = strip(ui, bar_width);
            ui.text_in(at, Anchor::Left, (12.0, 0.0), line, text);
        }
        self.draw_panels(&input, &stats);
        let ui = &mut self.ui;
        crate::mission_notes::draw(
            ui,
            &stats.mission_lines,
            crate::mission_notes::shipped_look(),
        );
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
        let button = ui.place(bar, Anchor::Right, (6.0, 0.0), (110.0, 22.0));
        let label = if self.show_dots {
            "Dots: on"
        } else {
            "Dots: off"
        };
        if ui.button("toggle-dots", button, label, true).clicked {
            self.show_dots = !self.show_dots;
        }

        // Minimap bottom-right.
        if let Some(minimap) = &self.minimap {
            let frame = ui.place(
                ui.screen(),
                Anchor::BottomRight,
                (EDGE, EDGE),
                (MINIMAP_SIZE, MINIMAP_SIZE),
            );
            let map = minimap.map_size();
            let fov = fov_polygon(camera, (width as f32, height as f32), map);
            let palette = &self.dots;
            let ghost_dot = crate::fog_view::shipped_look().ghost_dot;
            let ghost_dot = Color(ghost_dot.0, ghost_dot.1, ghost_dot.2, 255);
            // Only what the local player sees, and the ghosts of structures it saw (WP8.4).
            let dots = self.show_dots.then(|| {
                crate::fog_view::minimap_dots(snap, ghosts).map(move |(pos, dot)| {
                    let [x, z] = vec2_cells_to_metres(pos);
                    let color = match dot {
                        crate::fog_view::Dot::Owner(o) => Self::dot_color(palette, o),
                        crate::fog_view::Dot::Ghost => ghost_dot,
                    };
                    ((x, z), color)
                })
            });
            if let Some((x, z)) = ui.minimap(
                minimap,
                "minimap",
                frame,
                Some(&fov),
                dots.into_iter().flatten(),
            ) {
                camera.set_focus(DVec2::new(f64::from(x), f64::from(z)));
            }
        }
        // The menu over everything (WP11.5a), with the real pointer.
        menu_actions.extend(crate::menu_view::finish_frame(ui, real, menu));
        self.menu_actions = menu_actions;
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

    /// Puts the sidebar back on its default tab at scroll 0 (a Restart or a new scene).
    pub fn reset_sidebar(&mut self) {
        self.sidebar = crate::sidebar_view::SidebarState::default();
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

    /// A click on the sidebar, as the next frame's [`Hud::take_sidebar_actions`] returns it (tests of what a
    /// frame does with it).
    #[cfg(test)]
    pub(crate) fn push_sidebar_action_for_test(&mut self, action: crate::sidebar::Action) {
        self.sidebar_actions.push(action);
    }

    /// Whether the UI took this frame's wheel movement.
    pub fn wheel_consumed(&self) -> bool {
        self.ui.wheel_consumed()
    }

    /// The UI scale (`ui.ron` scale times the window's DPI factor) of the
    /// last frame: strategic icons and their click size follow it.
    pub fn scale(&self) -> f32 {
        self.ui.scale()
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

    /// The panels below the top bar ([`draw_panels`]) with the build pictures chosen by
    /// [`Hud::set_sidebar_pictures`]; keeps what the sidebar's clicks asked for.
    fn draw_panels(&mut self, input: &UiInput, stats: &HudStats) {
        let pictures = self.active_pictures.and_then(|(i, tint)| {
            self.pictures
                .get(i)
                .map(|set| crate::sidebar_pictures::Pictures { set, tint })
        });
        self.sidebar_actions = draw_panels(
            &mut self.ui,
            input,
            stats,
            &mut self.sidebar,
            self.edge_band,
            self.minimap.is_some(),
            pictures,
        );
    }

    /// Packs the cursor pictures of `dir` into the UI's atlas (WP3.5).
    pub fn load_cursors(&mut self, dir: &Path) -> Result<sf_ui::CursorSet, sf_ui::CursorError> {
        sf_ui::CursorSet::load(dir, self.ui.atlas_mut())
    }

    /// Draws cursor `index` of `set` with its hotspot at `at` (physical
    /// pixels) over everything, panels included. Valid after [`Hud::frame`],
    /// which clears the list; call it last, before [`Hud::draw`].
    pub fn draw_cursor(&mut self, set: &sf_ui::CursorSet, index: usize, at: (f32, f32)) {
        self.ui.draw_cursor(set, index, at);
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

/// The panels of a frame below the top bar: the sidebar (which shows the credits itself) or, without
/// one, the credits readout in the corner, then the production readout. Each once; returns what the
/// sidebar's clicks asked for.
fn draw_panels(
    ui: &mut Ui,
    input: &UiInput,
    stats: &HudStats,
    sidebar: &mut crate::sidebar_view::SidebarState,
    edge_band_px: f32,
    minimap: bool,
    pictures: Option<crate::sidebar_pictures::Pictures<'_>>,
) -> Vec<crate::sidebar::Action> {
    let mut actions = Vec::new();
    match &stats.sidebar {
        Some(model) => {
            let setup = crate::sidebar_view::Setup {
                look: crate::sidebar_view::shipped_look(),
                money: crate::money_view::shipped_look(),
                edge_band_px,
                minimap,
            };
            actions = crate::sidebar_view::frame_with_pictures(
                ui, input, sidebar, model, &setup, pictures,
            );
        }
        None => {
            if let Some(money) = &stats.money {
                crate::money_view::draw_panel(ui, money, crate::money_view::shipped_look());
            }
        }
    }
    if !stats.production.is_empty() {
        crate::production_view::draw_panel(
            ui,
            &stats.production,
            crate::production_view::shipped_look(),
        );
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::production_view::Tone;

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

    fn quads(stats: &HudStats, only_production: bool) -> usize {
        let mut ui = Ui::new(UiConfig::default());
        let input = UiInput::default();
        ui.begin_frame(input, (1280, 720), 1.0);
        if only_production {
            crate::production_view::draw_panel(
                &mut ui,
                &stats.production,
                crate::production_view::shipped_look(),
            );
        } else {
            let mut state = crate::sidebar_view::SidebarState::default();
            draw_panels(&mut ui, &input, stats, &mut state, 4.0, false, None);
        }
        ui.draw_list().quad_count()
    }

    /// At every UI scale of the settings the centred top bar stays left of the sidebar in a 1280-wide
    /// window (up to 150 %), is what it always was at 100 %, and without a sidebar is unchanged.
    #[test]
    fn the_top_bar_does_not_reach_over_the_sidebar() {
        let side = crate::sidebar_view::shipped_look();
        let (w, band) = (1280.0_f32, 4.0_f32);
        for scale in [0.75_f32, 1.0, 1.25, 1.5] {
            let bar = top_bar_width(w, scale, true) * scale;
            let column = crate::sidebar_layout::layout(
                sf_ui::Rect::new(0.0, 0.0, w, 720.0),
                scale,
                side,
                band,
                true,
            )
            .column;
            assert!(
                w * 0.5 + bar * 0.5 <= column.x,
                "scale {scale}: the bar reaches {} and the column starts at {}",
                w * 0.5 + bar * 0.5,
                column.x
            );
        }
        assert_eq!(top_bar_width(1280.0, 1.0, true), 520.0);
        assert_eq!(top_bar_width(1920.0, 1.5, true), 520.0);
        assert_eq!(top_bar_width(1280.0, 1.5, false), 520.0);
        // A window too narrow for it does not make it vanish.
        assert_eq!(top_bar_width(1280.0, 2.0, true), 300.0);
    }

    fn assets() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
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

    /// The quads drawn from the sprites (the pictures and their masks) by the HUD's panels.
    fn sprite_quads(hud: &mut Hud, stats: &HudStats) -> usize {
        let input = UiInput::default();
        hud.ui.begin_frame(input, (1280, 720), 1.0);
        hud.draw_panels(&input, stats);
        hud.ui.draw_list().quads_with(sf_ui::Texture::Sprites)
    }

    /// WP11.17g: the game's UI atlas is 1024 x 1024 from the start, with the minimap's slot taken
    /// before anything else, so it never grows (and its texture is never made again) in a match.
    #[test]
    fn the_game_ui_reserves_1024_square() {
        assert_eq!(ATLAS_ROWS, 1024);
        let hud = Hud::new(&assets());
        let atlas = hud.ui.atlas();
        assert_eq!((atlas.width(), atlas.height()), (1024, 1024));
        let slot = hud.ui.minimap_slot().expect("the minimap's slot is taken");
        assert_eq!(
            (slot.w, slot.h),
            (MINIMAP_BAKE_SIDE + 2, MINIMAP_BAKE_SIDE + 2)
        );
    }

    /// WP11.17h fix round: the pictures the runner chooses with `set_sidebar_pictures` reach the
    /// sidebar the HUD draws: two sprite quads (the picture and its tinted mask) per shown item; none
    /// before a set is chosen.
    #[test]
    fn the_hud_draws_the_pictures_it_was_given() {
        let stats = sidebar_stats();
        let shown = stats.sidebar.as_ref().unwrap().items.len().min(10);
        let mut hud = Hud::new(&assets());
        assert_eq!(sprite_quads(&mut hud, &stats), 0);
        let report = hud.set_sidebar_pictures_from(
            assets,
            sf_data::units::Faction::Meridian,
            Color(191, 47, 47, 255),
        );
        assert_eq!(report, None);
        assert!(hud.sidebar_pictures().is_some());
        assert_eq!(shown, 10);
        assert_eq!(sprite_quads(&mut hud, &stats), 2 * shown);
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
            first.is_some_and(|e| e.contains("60x44")),
            "the file is named"
        );
        let again =
            hud.set_sidebar_pictures_from(|| panic!("the root is asked for again"), faction, tint);
        assert_eq!(again, None);
        assert!(hud.sidebar_pictures().is_none());
        assert_eq!(sprite_quads(&mut hud, &stats), 0);
    }

    /// The merge of 7460c3b drew the production readout twice (a darker panel, text drawn over
    /// itself): the panels of a frame lay it out exactly once.
    #[test]
    fn the_production_readout_is_drawn_once_per_frame() {
        let stats = HudStats {
            production: vec![
                ("barracks: rifleman 40%".to_owned(), Tone::Plain),
                ("vehicle factory: idle".to_owned(), Tone::Accent),
            ],
            ..HudStats::default()
        };
        let once = quads(&stats, true);
        assert!(once > 0);
        assert_eq!(quads(&stats, false), once);
        // Nothing to show: nothing drawn.
        assert_eq!(quads(&HudStats::default(), false), 0);
    }
}
