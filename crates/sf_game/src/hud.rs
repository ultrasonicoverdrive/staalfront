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
use sf_ui::{
    Anchor, Color, Minimap, MouseButton, Rect, Ui, UiConfig, UiInput, UiRenderer, fov_polygon,
};

use crate::hud_layout::{self, FrameMode, HudLayout};
use crate::menu::{Item, Menu};

/// Longest side of the baked minimap image in pixels.
const MINIMAP_BAKE_SIDE: u32 = 256;
/// Rows the game's UI atlas is given up front (WP11.17g): with the fixed width 1024 a square of
/// 4 MiB that holds the glyphs, the skin, the cursors, both factions' build pictures and the
/// minimap's slot. An engine constant (a texture size, not a look); pinned by
/// `the_game_ui_reserves_1024_square`.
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
    /// The faction whose set the sidebar draws and the tint of its team area.
    active_pictures: Option<(sf_data::units::Faction, Color)>,
    /// The asset root the pictures were read from, kept to filter them again when a tile's well
    /// changes size (a window resize, another UI scale).
    pictures_root: Option<std::path::PathBuf>,
    /// The blocks of the last frame (hit tests of the next frame's camera moves read it).
    layout: Option<HudLayout>,
    /// Where the HUD's frame stands on a window wider than 16:9 (the default: centred).
    frame_mode: FrameMode,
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
            pictures_root: None,
            layout: None,
            frame_mode: FrameMode::default(),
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
    /// later calls for it choose the coloured tiles without reading again. A set is read at the size
    /// of the last frame's well (the recipe's tile size before the first frame) and filtered again
    /// when the well changes ([`Hud::fit_pictures`]).
    pub fn set_sidebar_pictures_from(
        &mut self,
        assets: impl FnOnce() -> std::path::PathBuf,
        faction: sf_data::units::Faction,
        tint: Color,
    ) -> Option<String> {
        let mut report = None;
        let have = match self.pictures.iter().any(|p| p.faction() == faction) {
            true => true,
            false if self.pictures_failed.contains(&faction) => false,
            false => {
                let defs = sf_data::units::UnitDefs::embedded();
                let root = assets();
                let size = self
                    .well_size()
                    .unwrap_or_else(|| sf_data::pictures::Recipe::embedded().tile_size());
                let loaded = crate::sidebar_pictures::TilePictures::load_sized(
                    &root,
                    &defs,
                    faction,
                    self.ui.atlas_mut(),
                    size,
                );
                match loaded {
                    Ok(set) => {
                        self.pictures_root = Some(root);
                        self.pictures.push(set);
                        true
                    }
                    Err(e) => {
                        report = Some(e);
                        self.pictures_failed.push(faction);
                        false
                    }
                }
            }
        };
        self.active_pictures = have.then_some((faction, tint));
        report
    }

    /// The exact size of a tile's well in the last frame's layout, pixels (`None` before a frame).
    fn well_size(&self) -> Option<(u16, u16)> {
        self.layout.as_ref().map(|l| {
            let p = &l.deck_parts;
            (p.tile.0 as u16, p.well_h as u16)
        })
    }

    /// Filters the pictures again to the size of `layout`'s well when it changed, so a picture is
    /// drawn 1:1 into its well (WP11.17i). A set that cannot be resized (the atlas is full) is
    /// dropped: its tiles go back to the coloured ones, said once on the error stream.
    fn fit_pictures(&mut self, layout: &HudLayout) {
        let p = &layout.deck_parts;
        let size = (p.tile.0 as u16, p.well_h as u16);
        let Some(root) = self.pictures_root.clone() else {
            return;
        };
        let defs = sf_data::units::UnitDefs::embedded();
        let mut failed = Vec::new();
        for set in &mut self.pictures {
            if set.size() != size
                && let Err(e) = set.resize(&root, &defs, self.ui.atlas_mut(), size)
            {
                eprintln!(
                    "sf_game: build pictures of {:?} at {}x{}: {e}; the coloured tiles stay",
                    set.faction(),
                    size.0,
                    size.1
                );
                failed.push(set.faction());
            }
        }
        for f in failed {
            self.pictures_failed.push(f);
            self.pictures.retain(|p| p.faction() != f);
        }
        if self
            .active_pictures
            .is_some_and(|(f, _)| self.pictures_failed.contains(&f))
        {
            self.active_pictures = None;
        }
    }

    /// The build pictures the sidebar draws now, if any.
    pub fn sidebar_pictures(&self) -> Option<crate::sidebar_pictures::Pictures<'_>> {
        self.active_pictures.and_then(|(faction, tint)| {
            self.pictures
                .iter()
                .find(|p| p.faction() == faction)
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
        // With a menu open the game's panels are built blind (the input they get sees nothing).
        let input = crate::menu_view::begin_frame(
            &mut self.ui,
            real,
            (width, height),
            scale_factor,
            menu.is_some(),
        );
        // Where every block stands, once for the frame: drawing and hit tests read these rectangles.
        let hud = hud_layout::layout(
            self.ui.screen(),
            self.ui.scale(),
            hud_layout::shipped_look(),
            self.edge_band,
            self.frame_mode,
            self.minimap.is_some(),
        );
        self.fit_pictures(&hud);
        self.layout = Some(hud.clone());
        self.notice_strip(&stats, &hud);
        self.draw_panels(&input, &stats, &hud);
        let ui = &mut self.ui;
        crate::mission_notes::draw_in(
            ui,
            &stats.mission_lines,
            crate::mission_notes::shipped_look(),
            hud.mission,
            hud.scale,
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

        // The minimap block, bottom left: the strip with the dots toggle, the map under it.
        if let (Some(minimap), Some(block)) = (&self.minimap, hud.minimap) {
            ui.panel_rect(block.block);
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
        // A line is shortened (with an ellipsis) to the strip, never drawn over its edge.
        let fit = |ui: &Ui, at: Rect, line: &str| {
            let room = at.w - 24.0 * hud.scale;
            ui.shorten_in(sf_ui::Face::Body, line, ui.text_px(), room)
        };
        if let Some(replay) = &stats.replay {
            let at = strip(ui, first.w);
            let line = fit(ui, at, &replay.line);
            ui.text_in(at, Anchor::Left, (12.0, 0.0), &line, text);
            if let Some(v) = &replay.verdict {
                // The strip is as wide as the sentence needs, and the sentence is made smaller when even the whole
                // window is too narrow for it.
                let scale = ui.scale();
                let pad = f32::from(look.verdict_pad);
                let px0 = f32::from(v.px) * scale;
                let (text_w, _) = ui.measure_px(&v.text, px0);
                let (px, width) =
                    verdict_fit(text_w, px0, scale, pad, first.w / scale, ui.screen().w);
                let pad = pad * scale;
                let at = strip(ui, width * scale);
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
            let at = strip(ui, first.w);
            let line = fit(ui, at, line);
            ui.text_in(at, Anchor::Left, (12.0, 0.0), &line, text);
        }
        if let Some(line) = &stats.notice_line {
            let at = strip(ui, first.w);
            let line = fit(ui, at, line);
            ui.text_in(at, Anchor::Left, (12.0, 0.0), &line, text);
        }
    }

    /// Puts the camera's focus on `target` so that it lands in the middle of the part of the window the
    /// player plays in (the window less the deck's height), as of the last frame's layout; before a
    /// frame it is the plain focus. For a group recalled by a double tap and the mission's camera;
    /// not for `--focus` and not for a loaded game's saved camera, which stay exact.
    pub fn centre_camera(&self, camera: &mut Camera, target: DVec2) {
        let at = match &self.layout {
            Some(l) => hud_layout::focus_for(camera, target, l.play, l.window),
            None => target,
        };
        camera.set_focus(at);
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
    fn draw_panels(&mut self, input: &UiInput, stats: &HudStats, hud: &HudLayout) {
        let pictures = self.active_pictures.and_then(|(faction, tint)| {
            self.pictures
                .iter()
                .find(|p| p.faction() == faction)
                .map(|set| crate::sidebar_pictures::Pictures { set, tint })
        });
        self.sidebar_actions = draw_panels(
            &mut self.ui,
            input,
            stats,
            &mut self.sidebar,
            pictures,
            hud,
            self.edge_band,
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

/// The panels of a frame: the deck with its resources plate or, without a deck (the crowd scene),
/// the credits readout on the plate's place; the selection slot with the production readout. Each
/// once; returns what the deck's clicks asked for.
fn draw_panels(
    ui: &mut Ui,
    input: &UiInput,
    stats: &HudStats,
    sidebar: &mut crate::sidebar_view::SidebarState,
    pictures: Option<crate::sidebar_pictures::Pictures<'_>>,
    hud: &HudLayout,
    edge_band_px: f32,
) -> Vec<crate::sidebar::Action> {
    let mut actions = Vec::new();
    match &stats.sidebar {
        Some(model) => {
            let setup = crate::sidebar_view::Setup {
                look: crate::sidebar_view::shipped_look(),
                money: crate::money_view::shipped_look(),
                edge_band_px,
                minimap: hud.minimap.is_some(),
            };
            actions =
                crate::sidebar_view::frame_in(ui, input, sidebar, model, &setup, pictures, hud);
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
    selection_slot(ui, stats, hud);
    actions
}

/// The selection slot beside the minimap block (WP11.17i, until the selection panel of a later
/// package): "N selected" or "inspecting" over the production readout of the selected factory. Not
/// drawn while nothing is selected and no factory shows its queue, nor when the window has no room
/// for it ([`HudLayout::selection_slot`]).
fn selection_slot(ui: &mut Ui, stats: &HudStats, hud: &HudLayout) {
    let Some(slot) = hud.selection_slot else {
        return;
    };
    let words = &hud_layout::shipped_look().words;
    let header = if stats.inspecting {
        Some(words.inspecting.clone())
    } else if stats.selected > 0 {
        Some(format!("{} {}", stats.selected, words.selected))
    } else {
        None
    };
    if header.is_none() && stats.production.is_empty() {
        return;
    }
    ui.panel_rect(slot);
    crate::production_view::draw_in(
        ui,
        header.as_deref(),
        &stats.production,
        crate::production_view::shipped_look(),
        slot,
        hud.scale,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fog_view::GhostBook;
    use crate::production_view::Tone;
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
        let minimap = Minimap::bake(&map, 64);
        hud.set_minimap_image(&minimap);
        hud.minimap = Some(minimap);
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

    /// The quads drawn from the sprites (the pictures and their masks) by the HUD's panels.
    fn sprite_quads(hud: &mut Hud, stats: &HudStats) -> usize {
        run(hud, (1280, 720), 1.0, UiInput::default(), stats.clone());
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
        run(
            &mut hud,
            (1920, 1080),
            1.0,
            UiInput::default(),
            stats.clone(),
        );
        assert_eq!(hud.sidebar_pictures().unwrap().set.size(), (60, 44));
        // 1280 x 720: compact, 52 x 38.
        run(
            &mut hud,
            (1280, 720),
            1.0,
            UiInput::default(),
            stats.clone(),
        );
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
        run(
            &mut hud,
            (1920, 1080),
            1.0,
            UiInput::default(),
            stats.clone(),
        );
        assert_eq!(hud.sidebar_pictures().unwrap().set.size(), (60, 44));
        run(&mut hud, (1920, 1080), 1.5, UiInput::default(), stats);
        assert_eq!(hud.sidebar_pictures().unwrap().set.size(), (78, 57));
    }

    /// The merge of 7460c3b drew the production readout twice (text drawn over itself): the panels of
    /// a frame lay it out exactly once, in the selection slot.
    #[test]
    fn the_production_readout_is_drawn_once_per_frame() {
        let stats = HudStats {
            production: vec![
                ("barracks: rifleman 40%".to_owned(), Tone::Plain),
                ("vehicle factory: idle".to_owned(), Tone::Accent),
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
        let mut hud = hud_with_minimap();
        let stats = HudStats {
            selected: 3,
            ..HudStats::default()
        };
        run(&mut hud, (1920, 1080), 1.0, UiInput::default(), stats);
        let slot = hud.layout().unwrap().selection_slot.unwrap();
        assert!(hud.ui.blocks_pointer_at(slot.x + 1.0, slot.y + 1.0));
        let boxes = hud.ui.text_boxes().to_vec();
        let header = boxes
            .iter()
            .find(|b| b.x >= slot.x && b.y >= slot.y && b.bottom() <= slot.bottom());
        assert!(header.is_some(), "a header line in the slot");
        let words = &hud_layout::shipped_look().words;
        assert_eq!(
            (words.selected.as_str(), words.inspecting.as_str()),
            ("selected", "inspecting")
        );
    }

    /// WP11.17i: the player's HUD shows no developer numbers (fps, units, tick): `HudStats` has no
    /// field for them (the F1 panel has the numbers). Naming every field here makes a new one a
    /// compile error until this test is looked at.
    #[test]
    fn the_player_hud_shows_no_developer_numbers() {
        let HudStats {
            selected: _,
            inspecting: _,
            build_line: _,
            notice_line: _,
            money: _,
            production: _,
            result: _,
            sidebar: _,
            replay: _,
            mission_lines: _,
        } = HudStats::default();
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
            on.extend(l.selection_slot);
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

    /// The notice strip: every line of it stays between the two top clusters and clear of the other blocks.
    #[test]
    fn the_notice_strip_stays_between_the_top_clusters() {
        let stats = HudStats {
            build_line: Some("Power plant: choose a place".to_owned()),
            notice_line: Some("Game saved".to_owned()),
            replay: Some(ReplayHud {
                line: "REPLAY 4x (3.6x) - 12:40 / 30:00 - tick 15200 - view: player 0".to_owned(),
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
            run(&mut hud, size, dpi, UiInput::default(), stats.clone());
            let l = hud.layout().unwrap().clone();
            let strips: Vec<Rect> = hud
                .ui
                .text_boxes()
                .iter()
                .copied()
                .filter(|b| {
                    b.y < l.mission.y + 3.0 * l.notice.h
                        && b.x > l.mission.right()
                        && b.right() < l.resources.x
                })
                .collect();
            assert!(strips.len() >= 3, "{size:?}: {strips:?}");
            let others = [l.resources, l.deck, l.minimap.unwrap().block];
            for t in &strips {
                assert!(
                    t.x >= l.notice.x && t.right() <= l.notice.right() + 1.0,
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
}
