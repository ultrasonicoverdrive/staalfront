//! The in-game HUD (WP1.12, rebuilt as the low deck in WP11.17i, `docs/rules/hud.md`): the minimap
//! block bottom left with the selection slot beside it, the build deck and the resources plate on the
//! right, the mission cluster and the notice strip at the top. Where each stands is
//! [`crate::hud_layout`], computed once per frame; drawing and hit tests read the same rectangles.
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
use sf_ui::{Color, Minimap, MouseButton, Rect, Ui, UiConfig, UiInput, UiRenderer, fov_polygon};

use crate::hud_layout::{self, FrameMode, HudLayout};
use crate::menu::{Item, Menu};
use crate::selection_panel::Livery;

/// Longest side of the baked minimap image in pixels.
const MINIMAP_BAKE_SIDE: u32 = 256;
/// Rows the game's UI atlas is given up front (WP11.17g): with the fixed width 1024 a square of
/// 4 MiB that holds the glyphs, the skin, the cursors, both factions' build pictures and the
/// minimap's slot. Tile wells above about 90 x 66 pixels (2560 x 1440 and 4K at UI scale 2) need
/// the pictures' large block: the atlas then grows once, to 2048 rows. An engine constant (a texture
/// size, not a look); pinned by `the_game_ui_reserves_1024_square`.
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
    /// The build pictures in the atlas: one faction's set (WP11.17h).
    pictures: Option<crate::sidebar_pictures::TilePictures>,
    /// The atlas room every set is written into.
    picture_room: crate::sidebar_pictures::PictureRoom,
    /// The faction whose pictures could not be loaded, and the well they were asked for: said once,
    /// its coloured tiles stay, tried again when the well has another size.
    pictures_failed: Option<(sf_data::units::Faction, Option<(u16, u16)>)>,
    /// The large picture of the one selected thing.
    portrait: crate::sidebar_pictures::Portrait,
    /// How often a set was read and filtered (tests: not every frame).
    picture_loads: u32,
    /// The size of a tile's well, once it stands still.
    well: Well,
    /// The faction whose set the sidebar draws and the tint of its team area.
    active_pictures: Option<(sf_data::units::Faction, Color)>,
    /// The asset root the pictures were read from, kept to filter them again when a tile's well
    /// changes size (a window resize, another UI scale).
    pictures_root: Option<std::path::PathBuf>,
    /// The blocks of the last frame.
    layout: Option<HudLayout>,
    /// Where the HUD's frame stands on a window wider than 16:9 (the default: centred).
    frame_mode: FrameMode,
    /// `--no-hud`: the frame builds nothing but the menu.
    hidden: bool,
}

/// The size of a tile's picture well from frame to frame. Filtering a set reads some 25 files, so the
/// pictures follow the well only when it has kept one size for a few frames, not at every step of a
/// window that is being dragged.
#[derive(Clone, Copy, Debug, Default)]
struct Well {
    /// The size the pictures are made for; `None` before the first frame.
    settled: Option<(u16, u16)>,
    /// The size of the last frame, and for how many frames it has not changed.
    last: (u16, u16),
    frames: u16,
}

impl Well {
    /// Takes this frame's size; it counts at once in the first frame, else after `wait` frames.
    fn note(&mut self, size: (u16, u16), wait: u16) {
        if size == self.last {
            self.frames = self.frames.saturating_add(1);
        } else {
            (self.last, self.frames) = (size, 0);
        }
        if self.settled.is_none() || self.frames >= wait {
            self.settled = Some(size);
        }
    }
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
        // taken first: at the usual sizes it never grows, so its texture is made once (`ATLAS_ROWS`).
        ui.reserve_atlas_height(ATLAS_ROWS);
        ui.reserve_minimap(MINIMAP_BAKE_SIDE);
        // Beside the minimap's slot, on the rows that one takes anyway.
        let portrait = crate::sidebar_pictures::Portrait::reserve(ui.atlas_mut());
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
            pictures: None,
            picture_room: crate::sidebar_pictures::PictureRoom::default(),
            pictures_failed: None,
            portrait,
            picture_loads: 0,
            well: Well::default(),
            active_pictures: None,
            pictures_root: None,
            layout: None,
            frame_mode: FrameMode::default(),
            hidden: false,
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
    /// pictures are read). Returns the error to report: on the first failed read of a faction, and
    /// again when a well of another size failed too; other calls for it choose the coloured tiles
    /// without reading. A set is read at the size of the tile's well (the recipe's tile size before the
    /// first frame) and filtered again when the well changes ([`Hud::fit_pictures`]).
    pub fn set_sidebar_pictures_from(
        &mut self,
        assets: impl FnOnce() -> std::path::PathBuf,
        faction: sf_data::units::Faction,
        tint: Color,
    ) -> Option<String> {
        let mut report = None;
        let mut have = self
            .pictures
            .as_ref()
            .is_some_and(|p| p.faction() == faction);
        if !have && self.pictures_failed != Some((faction, self.well.settled)) {
            let size = self
                .well
                .settled
                .unwrap_or_else(|| sf_data::pictures::Recipe::embedded().tile_size());
            match self.load_pictures(assets(), faction, size) {
                Ok(()) => (have, self.pictures_failed) = (true, None),
                Err(e) => {
                    report = Some(e);
                    self.pictures_failed = Some((faction, self.well.settled));
                }
            }
        }
        self.active_pictures = have.then_some((faction, tint));
        report
    }

    /// Reads and filters the set of `faction` for a well of `size` pixels into the pictures' room,
    /// over the set that was there. On an error the set there stays as it was.
    fn load_pictures(
        &mut self,
        root: std::path::PathBuf,
        faction: sf_data::units::Faction,
        size: (u16, u16),
    ) -> Result<(), String> {
        self.picture_loads += 1;
        let set = crate::sidebar_pictures::TilePictures::load_in(
            &root,
            &sf_data::pictures::Manifest::embedded(),
            &sf_data::units::UnitDefs::embedded(),
            faction,
            self.ui.atlas_mut(),
            &mut self.picture_room,
            size,
        )?;
        self.pictures = Some(set);
        self.pictures_root = Some(root);
        Ok(())
    }

    /// Notes the size of `layout`'s tile well and, when it has changed and stands still, filters the
    /// pictures again to it, so a picture is drawn 1:1 into its well (WP11.17i). Every other frame
    /// this compares two sizes and nothing else. A set that cannot be read again stays as it is,
    /// stretched to the well, said once on the error stream.
    fn fit_pictures(&mut self, layout: &HudLayout) {
        let p = &layout.deck_parts;
        let size = (p.tile.0 as u16, p.well_h as u16);
        let first = self.well.settled.is_none();
        self.well
            .note(size, hud_layout::shipped_look().picture_settle_frames);
        if first && let Some((_, at)) = &mut self.pictures_failed {
            // A read that failed before the first frame is not tried again for its size.
            *at = self.well.settled;
        }
        let (Some(size), Some(set)) = (self.well.settled, &self.pictures) else {
            return;
        };
        if set.asked() == size {
            return;
        }
        let faction = set.faction();
        let Some(root) = self.pictures_root.clone() else {
            return;
        };
        if let Err(e) = self.load_pictures(root, faction, size) {
            eprintln!(
                "sf_game: build pictures of {faction:?} at {}x{}: {e}; the old size stays",
                size.0, size.1
            );
            if let Some(set) = &mut self.pictures {
                set.keep_for(size);
            }
        }
    }

    /// The build pictures the sidebar draws now, if any.
    pub fn sidebar_pictures(&self) -> Option<crate::sidebar_pictures::Pictures<'_>> {
        self.active_pictures.and_then(|(faction, tint)| {
            self.pictures
                .as_ref()
                .filter(|p| p.faction() == faction)
                .map(|set| crate::sidebar_pictures::Pictures { set, tint })
        })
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
        // With a menu open the game's panels are built blind (the input they get sees nothing).
        let input = crate::menu_view::begin_frame(
            &mut self.ui,
            real,
            (width, height),
            scale_factor,
            menu.is_some(),
        );
        // Where every block stands, once for the frame: drawing and hit tests read these rectangles.
        let hud = self.lay_out(window, scale_factor, stats.sidebar.is_some());
        if self.hidden {
            // `--no-hud`: only the menu is drawn, with the real pointer.
            self.layout = Some(hud);
            self.sidebar_actions.clear();
            self.menu_actions = crate::menu_view::finish_frame(&mut self.ui, real, menu)
                .into_iter()
                .collect();
            return;
        }
        self.fit_pictures(&hud);
        self.layout = Some(hud.clone());
        // The whole HUD at its own scale, the notice lines, the toggle and the banner included; only the
        // menu over it keeps the scale of the settings.
        let ui_scale = self.ui.set_frame_scale(hud.scale);
        self.notice_strip(&stats, &hud);
        let ui = &mut self.ui;
        // While the slot shows a readout, the mission lines over it leave it room for two rows.
        let readout = stats.selected > 0 || stats.inspecting || !stats.production.is_empty();
        let max_bottom = hud
            .selection_slot
            .filter(|s| readout && hud.mission.x < s.right() && s.x < hud.mission.right())
            .map(|s| {
                let gutter = f32::from(hud_layout::shipped_look().gutter_px) * hud.scale;
                let two = crate::production_view::rows_height(
                    2,
                    crate::production_view::shipped_look(),
                    hud.scale,
                );
                s.bottom() - two - gutter
            });
        let mission = crate::mission_notes::draw_in(
            ui,
            &stats.mission_lines,
            crate::mission_notes::shipped_look(),
            hud.mission,
            hud.scale,
            max_bottom,
        );
        self.draw_panels(&input, &stats, &hud, mission);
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

        // The minimap block, bottom left: the strip with the dots toggle, the map under it.
        if let (Some(minimap), Some(block)) = (&self.minimap, hud.minimap) {
            ui.panel_rect(block.block);
            accent_edge(ui, block.block, hud.scale);
            strip_title(ui, &block, hud.scale);
            let label = &hud_layout::shipped_look().words.dots;
            if ui
                .button_ex("toggle-dots", block.toggle, label, true, self.show_dots)
                .clicked
            {
                self.show_dots = !self.show_dots;
            }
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
                block.map,
                Some(&fov),
                dots.into_iter().flatten(),
            ) {
                // A click puts the spot in the middle of the part of the window the player plays in,
                // not under the deck.
                let target = DVec2::new(f64::from(x), f64::from(z));
                camera.set_focus(hud_layout::focus_for(camera, target, hud.play, hud.window));
            }
        }
        // The menu over everything (WP11.5a), with the real pointer.
        ui.set_frame_scale(ui_scale);
        menu_actions.extend(crate::menu_view::finish_frame(ui, real, menu));
        self.menu_actions = menu_actions;
    }

    /// The notice strip at the top centre: the replay's line and verdict (WP13.2b), what is being
    /// built (WP6.2), and what a save or a load did (WP13.3a), one line each, one under the other.
    /// The gap between two is `menu_look.ron` (`replay.strip_gap`); the height of a line and the
    /// width are `hud.ron`.
    fn notice_strip(&mut self, stats: &HudStats, hud: &HudLayout) {
        let ui = &mut self.ui;
        let text = ui.theme().text.body;
        let look = &crate::menu_look::MenuLook::embedded().replay;
        let gap = (f32::from(look.strip_gap) * hud.scale).round();
        let first = hud.notice;
        let resources = hud.resources;
        let mut row = 0.0;
        let mut strip = |ui: &mut Ui, width: f32| {
            // Centred on the notice strip; a wide verdict that would reach under the resources plate
            // starts below it.
            let x = (first.x + (first.w - width) * 0.5).round().max(0.0);
            let mut y = first.y + row;
            if x + width > resources.x && x < resources.right() {
                y = y.max(resources.bottom() + gap);
            }
            let at = Rect::new(x, y, width, first.h);
            ui.panel_rect(at);
            row = (y - first.y) + first.h + gap;
            at
        };
        // The display face, as the panel and the deck's names (the count badge, the dots toggle and the
        // result banner are in the body face). A line is shortened (with an ellipsis) to the
        // strip, never drawn over its edge, and stands in the middle of its height.
        let face = sf_ui::Face::Display;
        let write = |ui: &mut Ui, at: Rect, line: &str| {
            let (px, pad) = (ui.text_px(), 12.0 * hud.scale);
            let line = ui.shorten_in(face, line, px, at.w - 2.0 * pad);
            let (_, h) = ui.measure_face(face, &line, px, 0.0);
            let y = (at.y + (at.h - h) * 0.5).round();
            ui.text_face_at(face, (at.x + pad, y), &line, px, text, 0.0);
        };
        if let Some(replay) = &stats.replay {
            let at = strip(ui, first.w);
            write(ui, at, &replay.line);
            if let Some(v) = &replay.verdict {
                // The strip is as wide as the sentence needs, and the sentence is made smaller when even the whole
                // window is too narrow for it.
                let scale = ui.scale();
                let pad = f32::from(look.verdict_pad);
                let px0 = f32::from(v.px) * scale;
                let (text_w, _) = ui.measure_face(face, &v.text, px0, 0.0);
                let (px, width) =
                    verdict_fit(text_w, px0, scale, pad, first.w / scale, ui.screen().w);
                let pad = pad * scale;
                let at = strip(ui, width * scale);
                let (_, text_h) = ui.measure_face(face, &v.text, px, 0.0);
                let y = (at.y + (at.h - text_h) * 0.5).round();
                let c = v.colour;
                let c = Color(c.0, c.1, c.2, c.3);
                ui.text_face_at(face, (at.x + pad, y), &v.text, px, c, 0.0);
            }
        }
        if let Some(line) = &stats.build_line {
            let at = strip(ui, first.w);
            write(ui, at, line);
        }
        if let Some(line) = &stats.notice_line {
            let at = strip(ui, first.w);
            write(ui, at, line);
        }
    }

    /// Where every block stands in a window of `window` physical pixels at DPI factor `scale_factor`;
    /// `deck`: the scene has a build deck. Without one, and with the HUD hidden (`--no-hud`), the whole
    /// window is the play rectangle.
    fn lay_out(&self, window: (u32, u32), scale_factor: f64, deck: bool) -> HudLayout {
        hud_layout::layout(
            Rect::new(0.0, 0.0, window.0 as f32, window.1 as f32),
            self.ui.config().effective_scale(scale_factor),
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

    /// Puts the sidebar back on its default tab at scroll 0 (a Restart or a new scene).
    pub fn reset_sidebar(&mut self) {
        self.sidebar = crate::sidebar_view::SidebarState::default();
    }

    /// The minimap of `map` without a GPU, as [`Hud::attach`] leaves it (the selection slot stands beside it).
    #[cfg(test)]
    pub(crate) fn bake_minimap_for_test(&mut self, map: &Map, side: u32) {
        let minimap = Minimap::bake(map, side);
        self.set_minimap_image(&minimap);
        self.minimap = Some(minimap);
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
            self.pictures
                .as_ref()
                .filter(|p| p.faction() == faction)
                .map(|set| crate::sidebar_pictures::Pictures { set, tint })
        });
        self.sidebar_actions =
            draw_panels(&mut self.ui, input, stats, &mut self.sidebar, pictures, hud);
        // The large picture of one thing: made here, when the panel asks for another kind or size. When it
        // cannot be had the deck's small one stands in, if the deck has the thing's faction.
        let (portrait, root) = (&mut self.portrait, self.pictures_root.as_deref());
        let mut large = |ui: &mut Ui, (livery, kind): (Livery, sf_sim::Kind), size| {
            let of = (livery.faction, kind);
            root.and_then(|root| portrait.sprite(ui.atlas_mut(), root, of, size))
                .or_else(|| {
                    let set = pictures?.set;
                    (set.faction() == livery.faction).then(|| set.sprite(kind))?
                })
        };
        selection_slot(&mut self.ui, stats, hud, mission, pictures, &mut large);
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

/// The panels of a frame: the deck with its resources plate or, without a deck (the crowd scene),
/// the credits readout on the plate's place. Returns what the deck's clicks asked for.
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
            accent_edge(ui, hud.deck, hud.scale);
        }
        None => {
            if let Some(money) = &stats.money {
                crate::money_view::draw_in(
                    ui,
                    money,
                    crate::money_view::shipped_look(),
                    hud.resources,
                    hud.scale,
                );
            }
        }
    }
    actions
}

/// The thin edge in the accent colour along the top of `block` (the deck and the minimap block).
fn accent_edge(ui: &mut Ui, block: Rect, scale: f32) {
    let t = (f32::from(hud_layout::shipped_look().accent_edge_px) * scale)
        .round()
        .max(1.0);
    let accent = ui.accent_color();
    ui.fill(Rect::new(block.x, block.y, block.w, t), accent);
}

/// The title in the minimap block's strip, left of the dots toggle.
fn strip_title(ui: &mut Ui, block: &hud_layout::MinimapBlock, scale: f32) {
    let look = hud_layout::shipped_look();
    let px = f32::from(look.title_px) * scale;
    let (strip, pad) = (block.strip, (f32::from(look.margin_px) * scale).round());
    let room = block.toggle.x - strip.x - 2.0 * pad;
    let title = ui.shorten_in(sf_ui::Face::Display, &look.words.map, px, room);
    let (_, h) = ui.measure_face(sf_ui::Face::Display, &title, px, 0.0);
    let at = (strip.x + pad, (strip.y + (strip.h - h) * 0.5).round());
    let heading = ui.theme().text.heading;
    ui.text_face_at(sf_ui::Face::Display, at, &title, px, heading, 0.0);
}

/// The selection slot (WP11.17i, until the selection panel of a later package): "N selected" or
/// "inspecting" over the production readout of the selected factory, on a plate as high as its rows,
/// at most [`HudLayout::selection_slot`], on the slot's lower edge and under `mission`, the box the
/// mission lines took. One selected factory has no header: its readout begins with its name. Not drawn
/// while nothing is selected and no factory shows its queue.
fn selection_slot(
    ui: &mut Ui,
    stats: &HudStats,
    hud: &HudLayout,
    mission: Option<Rect>,
    pictures: Option<crate::sidebar_pictures::Pictures<'_>>,
    large: crate::selection_panel_view::LargePicture,
) {
    let Some(slot) = hud.selection_slot else {
        return;
    };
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
        return;
    }
    let gutter = f32::from(hud_layout::shipped_look().gutter_px) * hud.scale;
    let top = mission
        .filter(|m| m.x < slot.right() && slot.x < m.right())
        .map_or(slot.y, |m| slot.y.max((m.bottom() + gutter).ceil()));
    let look = crate::production_view::shipped_look();
    if let Some(panel) = &stats.panel {
        let area = Rect::new(slot.x, top, slot.w, (slot.bottom() - top).max(0.0));
        let d = crate::selection_panel_view::Draw {
            look,
            scale: hud.scale,
            well: pictures.map_or((hud.deck_parts.tile.0, hud.deck_parts.well_h), |p| {
                let (w, h) = p.set.size();
                (f32::from(w), f32::from(h))
            }),
            tile: hud.deck_parts.tile,
            bar_h: hud.deck_parts.bar_h,
            tile_back: {
                let c = crate::sidebar_view::shipped_look().colors.tile_back;
                sf_ui::Color(c.0, c.1, c.2, c.3)
            },
            strip_back: {
                let c = crate::sidebar_view::shipped_look().colors.strip_back;
                sf_ui::Color(c.0, c.1, c.2, c.3)
            },
            pictures,
            lines: &stats.production,
            selected_word: &words.selected,
        };
        if crate::selection_panel_view::draw(ui, panel, area, &d, large) {
            return;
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
        return;
    }
    let h = crate::production_view::rows_height(rows.len(), look, hud.scale);
    let plate = Rect::new(slot.x, slot.bottom() - h, slot.w, h);
    ui.panel_rect(plate);
    crate::production_view::draw_rows(ui, &rows, look, plate, hud.scale);
}

#[cfg(test)]
mod tests {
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
        hud.bake_minimap_for_test(&map, 64);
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

    /// Runs frames until the pictures have followed the well.
    fn settle(hud: &mut Hud, size: (u32, u32), dpi: f64, stats: &HudStats) {
        for _ in 0..=hud_layout::shipped_look().picture_settle_frames {
            run(hud, size, dpi, UiInput::default(), stats.clone());
        }
    }

    /// The quads drawn from the sprites (the pictures and their masks) by the HUD's panels.
    fn sprite_quads(hud: &mut Hud, stats: &HudStats) -> usize {
        run(hud, (1280, 720), 1.0, UiInput::default(), stats.clone());
        hud.ui.draw_list().quads_with(sf_ui::Texture::Sprites)
    }

    /// WP11.17g: the game's UI atlas is 1024 x 1024 from the start, with the minimap's slot taken
    /// before anything else, so it does not grow in a match at the usual sizes; the large block of the
    /// build pictures (big wells) makes it 2048 rows once.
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
    /// deck the HUD draws: two sprite quads (the picture and its tinted mask) per shown item; none
    /// before a set is chosen. The deck shows up to 16 tiles (WP11.17i).
    #[test]
    fn the_hud_draws_the_pictures_it_was_given() {
        let stats = sidebar_stats();
        let shown = stats.sidebar.as_ref().unwrap().items.len().min(16);
        let mut hud = Hud::new(&assets());
        assert_eq!(sprite_quads(&mut hud, &stats), 0);
        let report = hud.set_sidebar_pictures_from(
            assets,
            sf_data::units::Faction::Meridian,
            Color(191, 47, 47, 255),
        );
        assert_eq!(report, None);
        assert!(hud.sidebar_pictures().is_some());
        assert!(shown >= 8, "the structures tab has {shown} items");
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
            first.is_some_and(|e| e.contains("240x176")),
            "the master file is named"
        );
        let again =
            hud.set_sidebar_pictures_from(|| panic!("the root is asked for again"), faction, tint);
        assert_eq!(again, None);
        assert!(hud.sidebar_pictures().is_none());
        assert_eq!(sprite_quads(&mut hud, &stats), 0);
    }

    /// WP11.17i: the pictures are filtered to the exact size of the tile's well in the window at
    /// hand and drawn 1:1; a window that changes the well filters them again (no leftover size).
    #[test]
    fn the_pictures_follow_the_size_of_the_well() {
        let stats = sidebar_stats();
        let mut hud = Hud::new(&assets());
        let tint = Color(191, 47, 47, 255);
        let faction = sf_data::units::Faction::Meridian;
        assert_eq!(hud.set_sidebar_pictures_from(assets, faction, tint), None);
        // 1920 x 1080 at scale 1: full metrics, a 60 x 44 well.
        settle(&mut hud, (1920, 1080), 1.0, &stats);
        assert_eq!(hud.sidebar_pictures().unwrap().set.size(), (60, 44));
        // 1280 x 720: compact, 52 x 38.
        settle(&mut hud, (1280, 720), 1.0, &stats);
        assert_eq!(hud.sidebar_pictures().unwrap().set.size(), (52, 38));
        // The picture quads are as big as the well, 1:1: 52 x 38 each.
        let pics: Vec<Rect> = hud
            .ui
            .draw_list()
            .vertices
            .chunks_exact(4)
            .filter(|q| q[0].texture() == sf_ui::Texture::Sprites)
            .map(|q| {
                Rect::new(
                    q[0].pos[0],
                    q[0].pos[1],
                    q[2].pos[0] - q[0].pos[0],
                    q[2].pos[1] - q[0].pos[1],
                )
            })
            .collect();
        assert!(!pics.is_empty());
        assert!(pics.iter().all(|r| (r.w, r.h) == (52.0, 38.0)), "{pics:?}");
        // Back at 1080p, then at scale 1.5 (a 90 x 66 well in a 1920 x 1080 window at 720 logical: compact 78 x 57).
        settle(&mut hud, (1920, 1080), 1.0, &stats);
        assert_eq!(hud.sidebar_pictures().unwrap().set.size(), (60, 44));
        settle(&mut hud, (1920, 1080), 1.5, &stats);
        assert_eq!(hud.sidebar_pictures().unwrap().set.size(), (78, 57));
    }

    /// D1 and D2 of the first review: the pictures are read once and then left alone; a window that
    /// is dragged through many sizes reads nothing until it stands still, and then once.
    #[test]
    fn the_pictures_are_read_once_per_size_that_stands_still() {
        let stats = sidebar_stats();
        let faction = sf_data::units::Faction::Meridian;
        let tint = Color(191, 47, 47, 255);
        let mut hud = Hud::new(&assets());
        let frame = |hud: &mut Hud, size| {
            // As the runner does: the choice every frame, then the frame.
            assert_eq!(hud.set_sidebar_pictures_from(assets, faction, tint), None);
            run(hud, size, 1.0, UiInput::default(), stats.clone());
        };
        for _ in 0..50 {
            frame(&mut hud, (1920, 1080));
        }
        assert_eq!(hud.picture_loads, 1, "50 frames at one size");
        // Dragged smaller, a step each frame (the HUD shrinks with the window, and its wells).
        let wells: std::collections::BTreeSet<_> = (0..40)
            .map(|i| {
                frame(&mut hud, (780 - 8 * i, 440 - 4 * i));
                hud.well.last
            })
            .collect();
        assert!(wells.len() > 10, "{wells:?}");
        assert_eq!(hud.picture_loads, 1, "nothing is read while it moves");
        assert!(hud.sidebar_pictures().is_some(), "the old size is shown");
        for _ in 0..50 {
            frame(&mut hud, (1280, 720));
        }
        assert_eq!(hud.picture_loads, 2, "once when it stands still");
        assert_eq!(hud.sidebar_pictures().unwrap().set.size(), (52, 38));
    }

    /// D2 of the first review: UI scales 1 to 2 and back at 1080p, 1440p and 4K always end with the
    /// pictures, and no glyph is dropped for them.
    #[test]
    fn a_sweep_of_ui_scales_and_windows_keeps_the_pictures() {
        let stats = sidebar_stats();
        let faction = sf_data::units::Faction::Veyran;
        let mut hud = hud_with_minimap();
        let tint = Color(191, 47, 47, 255);
        assert_eq!(hud.set_sidebar_pictures_from(assets, faction, tint), None);
        settle(&mut hud, (1920, 1080), 1.0, &stats);
        assert_eq!(hud.ui.atlas().height(), ATLAS_ROWS, "1080p stays in 1024");
        for (size, dpi) in [
            ((1920, 1080), 1.0),
            ((2560, 1440), 1.0),
            ((3840, 2160), 2.0),
        ] {
            for scale in [1.0f32, 1.25, 1.5, 2.0, 1.5, 1.25, 1.0] {
                hud.set_user_scale(scale);
                settle(&mut hud, size, dpi, &stats);
                let what = format!("{size:?} dpi {dpi} scale {scale}");
                let set = hud
                    .sidebar_pictures()
                    .unwrap_or_else(|| panic!("{what}"))
                    .set;
                assert_eq!(Some(set.asked()), hud.well.settled, "{what}");
                if set.asked().0 <= 120 {
                    assert_eq!(set.size(), set.asked(), "{what}: 1:1");
                }
                assert!(hud.ui.draw_list().quads_with(sf_ui::Texture::Sprites) > 0);
                assert_eq!(hud.ui.dropped_glyphs(), 0, "{what}");
            }
        }
    }

    /// D2 of the first review: a set that could not be read is tried again when the well has another
    /// size, not before; a set that cannot be read again at a new size stays on the tiles.
    #[test]
    fn a_failed_set_is_tried_again_at_a_new_size() {
        let stats = sidebar_stats();
        let faction = sf_data::units::Faction::Meridian;
        let tint = Color(191, 47, 47, 255);
        let bad = || std::env::temp_dir().join("sf_game_no_assets_here");
        let mut hud = Hud::new(&assets());
        assert!(hud.set_sidebar_pictures_from(bad, faction, tint).is_some());
        settle(&mut hud, (1920, 1080), 1.0, &stats);
        assert_eq!(hud.set_sidebar_pictures_from(assets, faction, tint), None);
        assert!(hud.sidebar_pictures().is_none(), "the same size: not tried");
        settle(&mut hud, (1280, 720), 1.0, &stats);
        assert_eq!(hud.set_sidebar_pictures_from(assets, faction, tint), None);
        assert!(hud.sidebar_pictures().is_some(), "a new size: tried again");
        // The files are gone when the well changes: the old pictures stay, asked for once.
        hud.pictures_root = Some(bad());
        let loads = hud.picture_loads;
        settle(&mut hud, (1920, 1080), 1.0, &stats);
        settle(&mut hud, (1920, 1080), 1.0, &stats);
        assert_eq!(hud.picture_loads, loads + 1);
        assert_eq!(hud.sidebar_pictures().unwrap().set.size(), (52, 38));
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
        lands(&hud, (1920, 1080), true, 888.0);
        run(
            &mut hud,
            (1920, 1080),
            1.0,
            UiInput::default(),
            sidebar_stats(),
        );
        lands(&hud, (1280, 720), true, 552.0);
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
            Rect::new(0.0, 0.0, 1920.0, 888.0)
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
                "Vehicle factory: waiting for credits to build it",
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
            "Vehicle factory: waiting for credits to build it"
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
                    Some(l.resources),
                    Some(l.notice),
                    l.selection_slot,
                ];
                for b in blocks
                    .into_iter()
                    .flatten()
                    .chain(l.minimap.map(|m| m.block))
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

    /// L4 of the first review: the strip of the minimap block has its title, and the block and the
    /// deck an accent edge along the top.
    #[test]
    fn the_minimap_strip_has_a_title_and_the_blocks_an_accent_edge() {
        let mut hud = hud_with_minimap();
        hud.ui.record_texts();
        run(
            &mut hud,
            (1280, 720),
            1.0,
            UiInput::default(),
            sidebar_stats(),
        );
        let l = hud.layout().unwrap().clone();
        let block = l.minimap.unwrap();
        let (_, title) = hud.ui.texts().find(|(t, _)| *t == "Map").expect("a title");
        assert!(block.strip.contains(title.x, title.y) && title.bottom() <= block.strip.bottom());
        assert!(title.right() <= block.toggle.x);
        let accent = hud.ui.accent_color().to_array();
        for b in [block.block, l.deck] {
            let edge = hud.ui.draw_list().vertices.chunks_exact(4).any(|q| {
                q[0].color == accent && q[0].pos == [b.x, b.y] && q[2].pos == [b.right(), b.y + 2.0]
            });
            assert!(edge, "{b:?}");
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
            cursor: Some((1420.0, 960.0)),
            ..UiInput::default()
        };
        run(&mut hud, (1920, 1080), 1.0, on_tile, stats);
        let said: Vec<String> = hud.ui.texts().map(|(t, _)| t.to_lowercase()).collect();
        // The frame is full: the deck, the slot, the strip, the tooltip and the minimap all speak.
        for word in [
            "first of 3 selected",
            "game saved",
            "map",
            "structures",
            "credits 10000",
        ] {
            assert!(said.iter().any(|t| t == word), "{word}: {said:?}");
        }
        assert!(said.iter().any(|t| t.starts_with("time ")), "the tooltip");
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
            let mut on = vec![l.deck, l.resources, mm.block];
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

    /// The dots toggle lives in the minimap's strip (the id it had in the top bar), blocks the
    /// pointer, and a click flips it.
    #[test]
    fn the_dots_toggle_is_in_the_minimap_strip_and_a_click_flips_it() {
        let mut hud = hud_with_minimap();
        run(
            &mut hud,
            (1920, 1080),
            1.0,
            UiInput::default(),
            HudStats::default(),
        );
        let toggle = hud.layout().unwrap().minimap.unwrap().toggle;
        let strip = hud.layout().unwrap().minimap.unwrap().strip;
        assert!(
            strip.contains(toggle.x, toggle.y)
                && strip.contains(toggle.right() - 1.0, toggle.bottom() - 1.0)
        );
        assert!(hud.show_dots);
        let (x, y) = toggle.center();
        let press = UiInput {
            cursor: Some((x, y)),
            down: [true, false, false],
            pressed: [true, false, false],
            ..UiInput::default()
        };
        run(&mut hud, (1920, 1080), 1.0, press, HudStats::default());
        let release = UiInput {
            cursor: Some((x, y)),
            released: [true, false, false],
            ..UiInput::default()
        };
        run(&mut hud, (1920, 1080), 1.0, release, HudStats::default());
        assert!(!hud.show_dots, "a click on the toggle turns the dots off");
    }

    /// The notice strip: every line of it, however long, is drawn, and stays between the two top
    /// clusters and clear of the other blocks.
    #[test]
    fn the_notice_strip_stays_between_the_top_clusters() {
        let long = " and a very long reason why this place will not do".repeat(4);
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
            let others = [l.resources, l.deck, l.minimap.unwrap().block, l.mission];
            for start in ["REPLAY", "Power plant", "Game saved"] {
                let (text, t) = hud
                    .ui
                    .texts()
                    .find(|(t, _)| t.starts_with(start))
                    .unwrap_or_else(|| panic!("{size:?}: {start} is not drawn"));
                assert!(text.ends_with("..."), "{size:?}: {text}");
                assert!(
                    t.x >= l.notice.x && t.right() <= l.notice.right(),
                    "{size:?}: {t:?} outside {:?}",
                    l.notice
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
            .find("self.hud.set_sidebar_pictures(local_faction(), tint);")
            .expect("the runner chooses the pictures of the local faction");
        let frame = src
            .find("\n            .frame(ctx, &mut self.camera, &self.snap, &self.ghosts, stats, menu);")
            .expect("the runner builds the HUD frame");
        assert!(
            call < frame,
            "the pictures are chosen before the frame is built"
        );
        let guard = src[..call].rfind("if self.catalog.is_some()").unwrap();
        assert!(call - guard < 300, "inside the catalog check");
    }

    // ---- WP11.17i part two: the selection panel, the mission cut, the setting, --no-hud ----

    use crate::selection_panel::{Entry, Group, One, Panel, Queue, Tile};

    fn one(name: &str, health: Option<(u32, u32)>, state: Option<&str>) -> One {
        One {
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
            for want in ["rifleman", "35 / 50", "enemy", "moving"] {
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

    /// The words are capitals as a player reads them ("Rifleman", "Idle"), in the display face, and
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
            raw.iter().any(|t| t == "Rifleman") && raw.iter().any(|t| t == "Idle"),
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
            let shown = words
                .iter()
                .filter(|w| !w.starts_with('+') && w.parse::<usize>().is_ok())
                .count();
            let more = words
                .iter()
                .filter_map(|w| w.strip_prefix('+')?.parse::<usize>().ok())
                .sum::<usize>();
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
        assert!(shown >= 4 && left > 0, "{words:?}");
        assert_eq!(shown * 10 + left, 200, "{words:?}");
    }

    /// The queue as tiles: the number of each item, the front one's percent, and a last tile that says how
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
                let numbers = words
                    .iter()
                    .filter(|w| !w.starts_with('+') && w.parse::<usize>().is_ok())
                    .count();
                let plus: usize = words
                    .iter()
                    .filter_map(|w| w.strip_prefix('+')?.parse::<usize>().ok())
                    .sum();
                let text_queue: usize = words
                    .iter()
                    .map(|w| match w.split_once(". ") {
                        Some((n, _)) if n.parse::<usize>().is_ok() => 1,
                        _ => 0,
                    } + w.strip_suffix(" more").and_then(|m| m.strip_prefix('+')?.parse().ok()).unwrap_or(0))
                    .sum();
                if numbers + plus > 0 {
                    // Tiles: every item has its number or is in the last tile's count.
                    assert_eq!(
                        numbers + plus,
                        queued,
                        "{what}: {all} ({numbers} numbers, {plus} plus)"
                    );
                    if queued > 0 {
                        assert!(all.contains("42%"), "{what}: {all}");
                    }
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
        for n in ["1", "2", "3", "4", "5"] {
            assert!(words.iter().any(|w| w == n), "tile {n}: {words:?}");
        }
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
        let mission: Vec<String> = (0..3)
            .map(|_| "hold the bridge hold the bridge hold the bridge hold the bridge hold the bridge hold the bridge hold the bridge hold the bridge".to_owned())
            .collect();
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
        let notice = hud.layout().unwrap().notice;
        for (i, (want, px)) in [(line, None), (verdict, Some(22.0)), ("Game saved", None)]
            .into_iter()
            .enumerate()
        {
            let px = px.unwrap_or(hud.ui.text_px());
            let (_, at) = hud.ui.texts().find(|(t, _)| *t == want).expect(want);
            let (w, h) = hud.ui.measure_face(sf_ui::Face::Display, want, px, 0.0);
            assert!((at.w - w).abs() < 0.01 && (at.h - h).abs() < 0.01, "{want}");
            assert_ne!(w, hud.ui.measure_px(want, px).0, "the faces differ");
            let gap = f32::from(crate::menu_look::MenuLook::embedded().replay.strip_gap);
            let strip = notice.y + i as f32 * (notice.h + gap);
            let off = (at.y + at.h * 0.5) - (strip + notice.h * 0.5);
            assert!(off.abs() <= 0.5, "{want}: {off} px off the middle");
        }
    }

    /// A HUD with the Meridian pictures and the panel of one `role`.
    fn hud_and_stats_of(role: &str) -> (Hud, HudStats) {
        let mut hud = hud_with_minimap();
        let tint = Color(191, 47, 47, 255);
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

    /// The quads of the large picture in the last frame: the picture and its mask, or none.
    fn portrait_quads(hud: &Hud) -> Vec<Vec<sf_ui::draw::Vertex>> {
        let l = hud.layout().unwrap();
        let (slot, least) = (l.selection_slot.unwrap(), 72.0 * l.scale);
        let quads = hud.ui.draw_list().vertices.chunks_exact(4);
        quads
            .filter(|q| q[0].texture() == sf_ui::Texture::Sprites)
            .filter(|q| slot.contains(q[0].pos[0], q[0].pos[1]))
            .filter(|q| q[2].pos[1] - q[0].pos[1] >= least - 1.0)
            .map(<[_]>::to_vec)
            .collect()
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
                    let pad = 8.0 * l.scale - 0.5;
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
                    if !portrait_quads(&hud).is_empty() {
                        with_picture += 1;
                        let cut = texts.iter().any(|(t, _)| t.ends_with("..."));
                        assert!(!cut, "{what}: {texts:?}");
                    }
                }
            }
        }
        assert!(with_picture >= 18, "{with_picture} of 135 have a picture");
    }

    /// A picture grows only while no detail goes for it: at 1366 x 768 the smallest one stands beside the
    /// whole price of the next unit, at 1920 x 1080 there is room for both.
    #[test]
    fn the_picture_does_not_grow_at_the_cost_of_the_price() {
        for (size, high) in [((1366, 768), 72.0), ((1920, 1080), 96.0)] {
            let (mut hud, mut stats) = hud_and_stats_of("barracks");
            if let (Some(Panel::One(thing)), Panel::One(made)) = (&mut stats.panel, factory(3)) {
                (thing.state, thing.health) = (None, Some((700, 700)));
                let next = Some(("rifleman", 100, 100));
                let queue = made.queue.unwrap();
                stats.production =
                    crate::production_view::factory_lines("barracks", None, &queue, next);
                thing.queue = Some(queue);
            }
            hud.ui.record_texts();
            run(&mut hud, size, 1.0, UiInput::default(), stats);
            let words = slot_words(&hud).join(" ");
            assert!(
                words.contains("next: rifleman (100 credits, 5 s)"),
                "{size:?}: {words}"
            );
            let heights: Vec<f32> = portrait_quads(&hud)
                .iter()
                .map(|q| q[2].pos[1] - q[0].pos[1])
                .collect();
            assert_eq!(heights, [high; 2], "{size:?}");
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
                    match portrait_quads(&hud).is_empty() {
                        true => without += 1,
                        false => with += 1,
                    }
                }
            }
        }
        assert!(with > 5 && without > 5, "{with} with, {without} without");
    }

    /// An inspected enemy is shown as its own faction's model in its own colour, a role that only the enemy
    /// has too; the pixels in the atlas are those of its master file.
    #[test]
    fn an_inspected_enemy_has_its_own_factions_picture_in_its_own_colour() {
        use sf_data::pictures::filter::box_filter;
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
            let quads = portrait_quads(&hud);
            assert_eq!(quads.len(), 2, "{role}: the picture and its mask");
            assert_eq!(quads[1][0].color, [40, 80, 200, 255], "{role}: the mask");
            let (from, to) = (quads[0][0].uv, quads[0][2].uv);
            let (x, y) = (from[0] as u32, from[1] as u32);
            let (w, h) = ((to[0] - from[0]) as u32, (to[1] - from[1]) as u32);
            let file = format!("ui/pictures/{role}_veyran_240x176.png");
            let master = sf_render::image::read_png(&assets().join(file)).unwrap();
            let half = &master.pixels[..240 * 176 * 4];
            let want = box_filter(half, 240, 176, w, h);
            let atlas = hud.ui.atlas();
            let got: Vec<u8> = (0..h)
                .flat_map(|j| (0..w).map(move |i| (i, j)))
                .flat_map(|(i, j)| atlas.texel(x + i, y + j))
                .collect();
            assert!(got == want, "{role}: not the pixels of the Veyran master");
        }
    }

    /// A thing without a picture has a plate without a hole: no sprite, and its name at the plate's margin.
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
            (stats, "Construction_center"),
            (neutral, "Rifleman"),
            (nobodys, "Rifleman"),
        ] {
            run(&mut hud, (1920, 1080), 1.0, UiInput::default(), stats);
            assert!(portrait_quads(&hud).is_empty());
            let slot = hud.layout().unwrap().selection_slot.unwrap();
            let texts = texts_in(&hud, slot);
            let (_, at) = texts
                .iter()
                .find(|(t, _)| t == name)
                .unwrap_or_else(|| panic!("{texts:?}"));
            assert_eq!(at.x, slot.x + 8.0);
        }
    }

    /// A picture that cannot be read is tried once for each kind, not at every change of the selection; the
    /// deck's small picture stands in.
    #[test]
    fn a_missing_large_picture_is_tried_once_for_each_kind() {
        let (mut hud, rifleman) = hud_and_stats_of("rifleman");
        let (_, tank) = hud_and_stats_of("light_tank");
        // The size of the well first, so the deck's own set is not read again below.
        settle(&mut hud, (1920, 1080), 1.0, &sidebar_stats());
        hud.pictures_root = Some(std::path::PathBuf::from("no/such/assets"));
        for _ in 0..3 {
            for stats in [&rifleman, &tank] {
                run(
                    &mut hud,
                    (1920, 1080),
                    1.0,
                    UiInput::default(),
                    stats.clone(),
                );
                assert_eq!(portrait_quads(&hud).len(), 2, "the small one stands in");
            }
        }
        assert_eq!((hud.portrait.reads, hud.portrait.fills), (2, 0));
    }

    /// What the selection panel costs per frame (WP11.17i part two): the whole HUD frame with a barracks with
    /// a queue selected, less the same frame with nothing selected, and the panel's words alone. The large
    /// picture is made in the first frame and stands in the atlas after that, as in the game.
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
        let base = sidebar_stats();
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
            let mut frame = |selected: bool| {
                mean(&mut || {
                    let (panel, production) = match selected {
                        true => made(),
                        false => (None, Vec::new()),
                    };
                    let stats = HudStats {
                        selected: u32::from(selected),
                        panel,
                        production,
                        ..base.clone()
                    };
                    let (input, size) = (UiInput::default(), (1920, 1080));
                    hud.frame_from(input, size, 1.0, &mut camera, &snap, &ghosts, stats, None);
                })
            };
            let (without, with) = (frame(false), frame(true));
            println!(
                "round {round}: HUD frame without a selection {without:.1} us, with {with:.1} us, \
                 panel {:.1} us of which its words {words_us:.1} us",
                with - without
            );
        }
        assert_eq!(portrait_quads(&hud).len(), 2, "the panel was drawn");
    }

    /// The large picture of one thing is as sharp as the screen: its texels are the quad's pixels, on
    /// whole pixels, at every size up to the master's; it is not the deck's small picture stretched.
    #[test]
    fn the_portrait_is_drawn_one_to_one() {
        for role in ["rifleman", "barracks"] {
            for (size, scale) in [((1280, 720), 1.0), ((1920, 1080), 1.0), ((2560, 1440), 1.5)] {
                let what = format!("{role} {size:?} x{scale}");
                let (mut hud, stats) = hud_and_stats_of(role);
                hud.set_user_scale(scale);
                run(&mut hud, size, 1.0, UiInput::default(), stats);
                let quads: Vec<_> = portrait_quads(&hud)
                    .into_iter()
                    .map(|q| (q[0].pos, q[2].pos, q[0].uv, q[2].uv))
                    .collect();
                assert_eq!(quads.len(), 2, "{what}: the picture and its mask");
                for (p0, p1, t0, t1) in quads {
                    let on_screen = (p1[0] - p0[0], p1[1] - p0[1]);
                    assert_eq!(on_screen, (t1[0] - t0[0], t1[1] - t0[1]), "{what}");
                    assert!(on_screen.1 >= 72.0 * scale, "{what}: {on_screen:?}");
                    assert_eq!((p0[0].fract(), p0[1].fract()), (0.0, 0.0), "{what}");
                }
            }
        }
    }

    /// The large picture is read when another kind is selected and filtered when the size changes; a
    /// frame without a change reads nothing and writes nothing into the atlas.
    #[test]
    fn the_portrait_is_made_only_when_the_kind_or_the_size_changes() {
        let (mut hud, stats) = hud_and_stats_of("rifleman");
        let (_, tank) = hud_and_stats_of("light_tank");
        let made = |hud: &Hud| (hud.portrait.reads, hud.portrait.fills);
        settle(&mut hud, (1920, 1080), 1.0, &stats);
        assert_eq!(made(&hud), (1, 1));
        let revision = hud.ui.atlas().revision();
        for _ in 0..20 {
            run(
                &mut hud,
                (1920, 1080),
                1.0,
                UiInput::default(),
                stats.clone(),
            );
        }
        assert_eq!(made(&hud), (1, 1));
        assert_eq!(hud.ui.atlas().revision(), revision, "nothing is uploaded");
        run(
            &mut hud,
            (1920, 1080),
            1.0,
            UiInput::default(),
            tank.clone(),
        );
        assert_eq!(made(&hud), (2, 2), "another kind");
        hud.set_user_scale(1.25);
        run(&mut hud, (1920, 1080), 1.0, UiInput::default(), tank);
        assert_eq!(made(&hud), (2, 3), "another size: the pixels were kept");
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
            cursor: Some((1420.0, 960.0)),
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
