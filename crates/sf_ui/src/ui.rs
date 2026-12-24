//! The immediate-mode UI: widgets declared every frame, pointer input that
//! the UI sees first.
//!
//! # Immediate mode
//! The game calls [`Ui::begin_frame`], declares panels, labels and buttons in
//! painter's order, and calls [`Ui::end_frame`]. A button's result (`clicked`)
//! comes back from the call that declares it, so there are no callbacks and no
//! widget tree to keep in sync with game state; the only state kept between
//! frames is which widget the left button went down on (`active`) and which
//! mouse buttons the UI has captured. Widgets are identified by a string id.
//!
//! # Input: the UI first
//! Every panel, button and area registers its rectangle as a *blocker*. At
//! [`Ui::end_frame`] the UI decides what it consumed this frame:
//!
//! * a **press** of any mouse button while the cursor is over a blocker is
//!   consumed, and that button stays *captured* until it is released, so a
//!   drag that started on the UI never leaks into the game when the cursor
//!   leaves the panel;
//! * a **wheel** notch while the cursor is over a blocker is consumed;
//! * a **release** is never consumed: the game always sees it, so nothing it
//!   considers held can get stuck.
//!
//! [`Ui::filter_for_game`] applies exactly that to a raw [`UiInput`]. A press
//! that started in the game and then moves over the UI (a camera drag) is not
//! captured and continues.

use crate::atlas::Atlas;
use crate::color::{Color, UiConfig};
use crate::draw::{DrawList, Layer, Texture, Uv};
use crate::layout::{Anchor, Rect, place, place_physical};
use crate::picture::PictureArray;
use crate::plate::{BoxLook, BoxParams, Cut, GrainLook};
use crate::skin::Skin;
use crate::text::{Face, Font, GlyphCache};
use crate::theme::{Accent, PlateKind, Theme};

/// The look of a button (WP11.17a). Every state has a mark besides its colour
/// (`docs/rules/ui_theme.md`), so no state is told by colour alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonState {
    /// No mark.
    Idle,
    /// The light bar at the left edge.
    Hover,
    /// A wider bar, the label one pixel down.
    Pressed,
    /// Four corner brackets and the bar (keyboard focus; WP11.17c gives it keys).
    Focus,
    /// Diagonal hatch strokes at the right end.
    Disabled,
    /// An underline in the accent (a current choice, a selected tab).
    Selected,
    /// The chosen one of a list (the chosen map): the plate of a current choice, its underline and four
    /// corner brackets, no bar.
    Lit,
}

impl ButtonState {
    pub const ALL: [ButtonState; 7] = [
        ButtonState::Idle,
        ButtonState::Hover,
        ButtonState::Pressed,
        ButtonState::Focus,
        ButtonState::Disabled,
        ButtonState::Selected,
        ButtonState::Lit,
    ];
}

/// What a caller may set on a plate's label besides the theme's defaults (the sidebar draws its
/// own text size; an empty tab has a dimmer label).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlateLabel {
    /// Text size in physical pixels (`None`: the UI's text size).
    pub px: Option<f32>,
    /// The label colour (`None`: the state's colour of the theme).
    pub color: Option<Color>,
    /// The current choice: its underline shows in every state but Disabled, not only at rest.
    pub selected: bool,
    /// The face of the label (`None`: the body face).
    pub face: Option<Face>,
    /// The button of a screen that goes on: the light plate with the dark label.
    pub primary: bool,
}

/// The mouse buttons the UI tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left = 0,
    Middle = 1,
    Right = 2,
}

/// One frame of pointer input, in physical window pixels. Independent of
/// winit; the game fills it from `sf_engine`'s `InputState`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiInput {
    /// Cursor position; `None` when it is outside the window.
    pub cursor: Option<(f32, f32)>,
    /// Button is down now, went down this frame, went up this frame
    /// (indexed by [`MouseButton`]).
    pub down: [bool; 3],
    pub pressed: [bool; 3],
    pub released: [bool; 3],
    /// Wheel notches this frame (positive = away from the user).
    pub wheel: f32,
}

impl UiInput {
    pub fn down(&self, b: MouseButton) -> bool {
        self.down[b as usize]
    }
    pub fn pressed(&self, b: MouseButton) -> bool {
        self.pressed[b as usize]
    }
    pub fn released(&self, b: MouseButton) -> bool {
        self.released[b as usize]
    }
}

/// What a button reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Response {
    /// The cursor is over it (and it is enabled).
    pub hovered: bool,
    /// The left button went down on it and is still held, cursor still over it.
    pub pressed: bool,
    /// The left button was released over it after going down on it.
    pub clicked: bool,
}

/// What an interactive area (the minimap) reports.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AreaResponse {
    pub hovered: bool,
    /// The left button went down on the area this frame.
    pub pressed: bool,
    /// The left button went down on the area earlier and is still held (the
    /// cursor may have left the area).
    pub dragging: bool,
    /// The left button was released this frame after going down on the area.
    pub released: bool,
    /// Cursor position while `pressed` or `dragging`.
    pub cursor: Option<(f32, f32)>,
}

/// FNV-1a: a stable, dependency-free id for a widget name.
fn widget_id(name: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in name.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

pub struct Ui {
    pub(crate) cfg: UiConfig,
    /// The shared look of menus and HUD (`assets/config/ui_theme.ron`).
    pub(crate) theme: Theme,
    accent: Accent,
    /// The smallest text size drawn this frame, physical pixels (WP11.17a pin).
    smallest_text: f32,
    /// The box of every text drawn since [`Ui::begin_frame`], physical pixels (fix round of
    /// WP11.17a: the tests check that no two texts meet and none leaves its panel).
    text_boxes: Vec<Rect>,
    /// The words of `text_boxes`, kept only after [`Ui::record_texts`] (tests).
    texts: Option<Vec<String>>,
    pub(crate) font: Font,
    /// The display face for titles and headings (fix round of WP11.17a).
    display: Font,
    pub(crate) atlas: Atlas,
    /// What stays in the atlas when the letters and signs start over ([`Ui::keep_atlas`]).
    kept: Option<crate::atlas::ShelfPacker>,
    /// The minimap image's room in the atlas (WP11.17g), with a one-texel edge on every side.
    pub(crate) minimap_slot: Option<crate::atlas::AtlasRect>,
    /// Size of the image written into the slot last; `None` until one is.
    pub(crate) minimap_size: Option<(u32, u32)>,
    /// The slot's texels being assembled (kept to spare the allocation of a fog update).
    pub(crate) minimap_scratch: Vec<u8>,
    /// The shapes of the radar map's marks, and the marks of this frame being put in order.
    pub(crate) marks: crate::radar_marks::MarkSheet,
    pub(crate) mark_order: Vec<crate::radar_marks::Mark>,
    glyphs: GlyphCache,
    /// The build pictures ([`Ui::set_pictures`]).
    pictures: PictureArray,
    /// The one upright picture ([`Ui::set_portrait`]) and which it is.
    portrait: PictureArray,
    portrait_of: Option<usize>,
    /// What moves ([`crate::motion`]).
    pub(crate) motion: crate::motion::Motion,
    /// The picture of [`Ui::map_picture`], one layer while it is drawn; the map it was painted from; and whether this
    /// frame drew it.
    pub(crate) map_texels: PictureArray,
    pub(crate) map_held: Option<crate::minimap::Minimap>,
    pub(crate) map_drawn: bool,
    /// The first texel of the grain tile in the atlas, once there is one ([`Ui::set_grain`]).
    grain: Option<(u32, u32)>,
    /// The signs drawn so far ([`Ui::sign`]) and the rings of the world layer ([`Ui::set_rings`]).
    pub(crate) signs: crate::signs::SignCache,
    pub(crate) rings: Option<crate::signs::Rings>,
    /// The colour of the side lines ([`Ui::set_side`]); none until a side is set.
    side: Color,
    pub(crate) skin: Skin,
    pub(crate) list: DrawList,
    /// What the game draws under the panels ([`Ui::world_layer`]).
    under: DrawList,
    scale: f32,
    screen: Rect,
    pub(crate) input: UiInput,
    /// Rectangles of everything declared this frame (and, between frames, of
    /// the last one).
    blockers: Vec<Rect>,
    /// The widget the left button went down on.
    active: Option<u64>,
    captured: [bool; 3],
    over_ui: bool,
    press_consumed: [bool; 3],
    wheel_consumed: bool,
}

impl Ui {
    pub fn new(cfg: UiConfig) -> Self {
        let mut atlas = Atlas::default();
        let theme = Theme::embedded();
        let skin = Skin::build(&mut atlas);
        Self {
            cfg,
            theme,
            accent: Accent::default(),
            smallest_text: f32::INFINITY,
            text_boxes: Vec::new(),
            texts: None,
            font: Font::embedded(),
            display: Font::of(Face::Display),
            atlas,
            kept: None,
            minimap_slot: None,
            minimap_size: None,
            minimap_scratch: Vec::new(),
            marks: crate::radar_marks::MarkSheet::default(),
            mark_order: Vec::new(),
            glyphs: GlyphCache::default(),
            pictures: PictureArray::default(),
            portrait: PictureArray::default(),
            portrait_of: None,
            motion: crate::motion::Motion::default(),
            map_texels: PictureArray::default(),
            map_held: None,
            map_drawn: false,
            signs: crate::signs::SignCache::default(),
            rings: None,
            grain: None,
            side: Color::TRANSPARENT,
            skin,
            list: DrawList::default(),
            under: DrawList::default(),
            scale: 1.0,
            screen: Rect::default(),
            input: UiInput::default(),
            blockers: Vec::new(),
            active: None,
            captured: [false; 3],
            over_ui: false,
            press_consumed: [false; 3],
            wheel_consumed: false,
        }
    }

    pub fn config(&self) -> &UiConfig {
        &self.cfg
    }

    /// The shared look (WP11.17a).
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// The faction accent the chrome wears (neutral = ochre).
    pub fn set_accent(&mut self, accent: Accent) {
        self.accent = accent;
    }

    /// The colour of the current accent.
    pub fn accent_color(&self) -> Color {
        self.theme.accents.get(self.accent)
    }

    /// The smallest text size drawn since [`Ui::begin_frame`], physical pixels (infinite when no
    /// text was drawn). Never under the theme's `min_text_px`.
    pub fn smallest_text_px(&self) -> f32 {
        self.smallest_text
    }

    /// The boxes of the texts drawn since [`Ui::begin_frame`] (top-left at the point the text was
    /// drawn at, the measured size with its letter spacing), in drawing order.
    pub fn text_boxes(&self) -> &[Rect] {
        &self.text_boxes
    }

    /// Keep the words of every text from now on ([`Ui::texts`]). For tests of what a frame says; the
    /// game never asks, so a frame of the game copies no text.
    pub fn record_texts(&mut self) {
        self.texts = Some(Vec::new());
        self.text_boxes.clear();
    }

    /// The texts drawn since [`Ui::begin_frame`] with their boxes, in drawing order; none without
    /// [`Ui::record_texts`].
    pub fn texts(&self) -> impl Iterator<Item = (&str, Rect)> {
        let words = self.texts.iter().flatten().map(String::as_str);
        words.zip(self.text_boxes.iter().copied())
    }

    /// A text size in physical pixels as it is drawn: whole pixels, never under the floor of the
    /// theme (`type_.min_text_px`, 12 physical pixels), whatever the UI scale.
    pub fn text_size(&self, px: f32) -> f32 {
        px.round().max(f32::from(self.theme.type_.min_text_px))
    }

    /// Replace the settings (hot reload); takes effect next frame.
    pub fn set_config(&mut self, cfg: UiConfig) {
        self.cfg = cfg;
    }

    /// Effective scale: config scale times the window's DPI factor.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Draws what follows in this frame at `scale` instead of the configured one, and returns the
    /// scale that was in force: for a HUD that is laid out smaller than asked to fit its window.
    /// [`Ui::begin_frame`] sets the configured scale again.
    pub fn set_frame_scale(&mut self, scale: f32) -> f32 {
        std::mem::replace(&mut self.scale, scale)
    }

    /// The window as a rectangle in physical pixels.
    pub fn screen(&self) -> Rect {
        self.screen
    }

    pub fn draw_list(&self) -> &DrawList {
        &self.list
    }

    /// The draw list of the world layer: drawn before (under) the panels of
    /// [`Ui::draw_list`].
    pub fn underlay(&self) -> &DrawList {
        &self.under
    }

    /// Draw on the world layer: shapes the game places over the scene but
    /// under the panels (WP3.3: selection rings, health bars, the drag
    /// rectangle). Cleared by [`Ui::begin_frame`]; may be used after
    /// [`Ui::end_frame`], so the game can draw what depends on this frame's
    /// camera after the UI was built. Does not block input.
    pub fn world_layer(&mut self) -> Layer<'_> {
        Layer::new(&mut self.under, self.skin.white, self.rings)
    }

    pub fn atlas(&self) -> &Atlas {
        &self.atlas
    }

    pub fn atlas_mut(&mut self) -> &mut Atlas {
        &mut self.atlas
    }

    /// Make the atlas `height` rows high now (WP11.17g: the game reserves 1024 x 1024 so the atlas
    /// never grows, and its texture is never made again, during a match).
    pub fn reserve_atlas_height(&mut self, height: u32) {
        self.atlas.reserve_height(height);
    }

    /// What is in the atlas now stays for good; the letters and signs that come after it may start over when
    /// the window or the scale changes and little room is left.
    pub fn keep_atlas(&mut self) {
        self.kept = Some(self.atlas.kept());
    }

    /// Glyphs the atlas had no room for (should stay 0).
    pub fn dropped_glyphs(&self) -> u32 {
        self.glyphs.dropped
    }

    /// Signs the atlas had no room for (should stay 0).
    pub fn dropped_signs(&self) -> u32 {
        self.signs.dropped
    }

    /// The build pictures of the UI, one layer each ([`crate::picture`]). Refused, with the old ones
    /// kept, when they are not all of `size`.
    pub fn set_pictures(&mut self, size: (u32, u32), layers: Vec<Vec<u8>>) -> Result<(), String> {
        self.pictures.set(size, layers)
    }

    pub fn pictures(&self) -> &PictureArray {
        &self.pictures
    }

    /// The upright picture [`Ui::portrait`] draws, RGBA of `size`: number `which` of the caller's. A texture of
    /// one picture that is written when another one is asked for and not before; the texels are the caller's to
    /// keep. Refused, with the old one kept, when `texels` is not of `size`.
    pub fn set_portrait(
        &mut self,
        which: usize,
        size: (u32, u32),
        texels: &[u8],
    ) -> Result<(), String> {
        if self.portrait_of != Some(which) {
            self.portrait.set(size, vec![texels.to_vec()])?;
            self.portrait_of = Some(which);
        }
        Ok(())
    }

    /// The texture of the portrait: one layer, or none before the first.
    pub fn portrait_texture(&self) -> &PictureArray {
        &self.portrait
    }

    /// The picture of [`Ui::map_picture`]: one layer while it is drawn, else none.
    pub fn map_texels(&self) -> &PictureArray {
        &self.map_texels
    }

    /// Packs the grain of `look` into the atlas for the boxes that ask for it ([`Ui::painted`]); once: a
    /// second call keeps the first tile. `false` when the atlas has no room.
    pub fn set_grain(&mut self, look: &GrainLook) -> bool {
        if self.grain.is_none() {
            let side = crate::plate::GRAIN_SIDE;
            let tile = crate::plate::grain_tile(look);
            self.grain = self.atlas.add(side, side, &tile).map(|r| (r.x, r.y));
        }
        self.grain.is_some()
    }

    // ---- frame ----

    /// Start a frame. `screen` is the window size in physical pixels, `dpi`
    /// the window's scale factor.
    pub fn begin_frame(&mut self, input: UiInput, screen: (u32, u32), dpi: f64) {
        self.list.clear();
        self.under.clear();
        self.blockers.clear();
        self.smallest_text = f32::INFINITY;
        self.text_boxes.clear();
        if let Some(texts) = &mut self.texts {
            texts.clear();
        }
        self.input = input;
        let before = (self.scale, self.screen);
        self.scale = self.cfg.effective_scale(dpi);
        self.screen = Rect::new(0.0, 0.0, screen.0 as f32, screen.1 as f32);
        if before != (self.scale, self.screen) {
            self.motion.forget_parts();
        }
        // Letters and signs are kept by size and never freed: another window or scale begins anew when little
        // room is left, so nothing goes undrawn after many of them.
        let full = self.atlas.used_rows() * 4 > self.atlas.height() * 3;
        if let Some(kept) = self
            .kept
            .as_ref()
            .filter(|_| full && before != (self.scale, self.screen))
        {
            self.atlas.back_to(kept);
            self.glyphs = GlyphCache::default();
            self.signs = crate::signs::SignCache::default();
        }
    }

    /// Finish the frame: decide what the UI consumed (see the module docs).
    pub fn end_frame(&mut self) {
        // The picture of a map lives as long as every frame draws it.
        if !std::mem::take(&mut self.map_drawn) && self.map_held.take().is_some() {
            self.map_texels.clear();
        }
        let over = self
            .input
            .cursor
            .is_some_and(|(x, y)| self.blockers.iter().any(|r| r.contains(x, y)));
        self.over_ui = over;
        for b in 0..3 {
            self.press_consumed[b] = self.input.pressed[b] && over;
            if self.press_consumed[b] {
                self.captured[b] = true;
            }
            if !self.input.down[b] {
                self.captured[b] = false;
            }
        }
        self.wheel_consumed = over && self.input.wheel != 0.0;
        if !self.input.down[0] {
            self.active = None;
        }
    }

    // ---- what the UI consumed ----

    /// The cursor is over a panel, button or area (as of the last
    /// [`Ui::end_frame`]).
    pub fn pointer_over_ui(&self) -> bool {
        self.over_ui
    }

    /// Would a click at `(x, y)` hit the UI? Uses the rectangles of the last
    /// frame, so it can answer in an event hook before this frame is built.
    pub fn blocks_pointer_at(&self, x: f32, y: f32) -> bool {
        self.blockers.iter().any(|r| r.contains(x, y))
    }

    /// The left button went down on the UI and is held over `rect` (as of the last [`Ui::end_frame`]).
    pub fn held_on(&self, rect: Rect) -> bool {
        let over = self.input.cursor.is_some_and(|(x, y)| rect.contains(x, y));
        over && self.input.down[0] && self.captured[0]
    }

    /// The press of `b` this frame went to the UI.
    pub fn press_consumed(&self, b: MouseButton) -> bool {
        self.press_consumed[b as usize]
    }

    /// `b` went down on the UI and has not been released yet.
    pub fn button_captured(&self, b: MouseButton) -> bool {
        self.captured[b as usize]
    }

    /// The wheel movement of this frame went to the UI.
    pub fn wheel_consumed(&self) -> bool {
        self.wheel_consumed
    }

    /// The input the game should act on: presses over the UI are removed,
    /// buttons captured by the UI do not count as held, the wheel is zeroed
    /// when the UI took it. Releases pass untouched. Call after
    /// [`Ui::end_frame`].
    pub fn filter_for_game(&self, raw: &UiInput) -> UiInput {
        let mut g = *raw;
        for b in 0..3 {
            g.pressed[b] &= !self.press_consumed[b];
            g.down[b] &= !self.captured[b];
        }
        if self.wheel_consumed {
            g.wheel = 0.0;
        }
        g
    }

    // ---- layout ----

    /// Place a box of `size` (logical px) in `parent` (physical px); see
    /// [`crate::layout::place`] for the offset convention.
    pub fn place(
        &self,
        parent: Rect,
        anchor: Anchor,
        offset: (f32, f32),
        size: (f32, f32),
    ) -> Rect {
        place(parent, anchor, offset, size, self.scale)
    }

    /// The default text size in physical pixels.
    pub fn text_px(&self) -> f32 {
        self.text_size(self.cfg.font_size * self.scale)
    }

    /// Size of `text` in physical pixels at `px` physical pixels (em size; the floor of
    /// [`Ui::text_size`] applies).
    pub fn measure_px(&self, text: &str, px: f32) -> (f32, f32) {
        self.font.measure(text, self.text_size(px))
    }

    /// Size of `text` with `tracking` extra physical pixels after every character but the last.
    pub fn measure_spaced(&self, text: &str, px: f32, tracking: f32) -> (f32, f32) {
        let (w, h) = self.font.measure(text, self.text_size(px));
        let gaps = text.chars().count().saturating_sub(1) as f32;
        (w + gaps * tracking, h)
    }

    /// [`Ui::measure_spaced`] in `face`.
    pub fn measure_face(&self, face: Face, text: &str, px: f32, tracking: f32) -> (f32, f32) {
        let font = self.face(face);
        let (w, h) = font.measure(text, self.text_size(px));
        let gaps = text.chars().count().saturating_sub(1) as f32;
        (w + gaps * tracking, h)
    }

    fn face(&self, face: Face) -> &Font {
        match face {
            Face::Body => &self.font,
            Face::Display => &self.display,
        }
    }

    /// Size of `text` in physical pixels at the default text size.
    pub fn measure(&self, text: &str) -> (f32, f32) {
        self.font.measure(text, self.text_px())
    }

    // ---- drawing ----

    fn block(&mut self, rect: Rect) {
        self.blockers.push(rect);
    }

    /// Replace the pointer input for the widgets declared from here on in this frame (WP11.5a). A
    /// menu that covers the game builds the game's panels with an input that sees nothing, then calls
    /// this with the real one, so only the menu's widgets can be hovered or clicked. What
    /// [`Ui::end_frame`] decides to consume uses the input set last.
    pub fn set_input(&mut self, input: UiInput) {
        self.input = input;
    }

    /// An invisible rectangle that takes the pointer like a panel does, without drawing anything (the
    /// whole window behind a menu: a click beside the menu is not the game's).
    pub fn block_rect(&mut self, rect: Rect) {
        self.block(rect);
    }

    /// A panel of the theme that blocks input.
    pub fn panel_rect(&mut self, rect: Rect) {
        self.block(rect);
        self.plate(rect, PlateKind::Panel);
    }

    /// A plate of the theme over `rect`. Does not block input.
    pub fn plate(&mut self, rect: Rect, kind: PlateKind) {
        let look = *self.theme.plates.get(kind);
        self.painted(rect, &look, Cut::None);
    }

    /// The band behind a row of a list, a little larger than the row. Does not block input.
    pub fn row_band(&mut self, row: Rect) {
        let out = |v: u16| (f32::from(v) * self.scale).round();
        let (x, y) = self.theme.row_out_px;
        let (x, y) = (out(x), out(y));
        let band = Rect::new(row.x - x, row.y - y, row.w + 2.0 * x, row.h + 2.0 * y);
        self.plate(band, PlateKind::Row);
    }

    /// A box painted as `look` over `rect` (WP11.17m-1, [`crate::plate`]), its corner cut as `cut` says.
    /// Does not block input.
    pub fn painted(&mut self, rect: Rect, look: &BoxLook, cut: Cut) {
        self.painted_ex(rect, look, cut, 0.0, 255);
    }

    /// [`Ui::painted`] with segments every `pitch` physical pixels (0 = none) and faded to `alpha`.
    pub fn painted_ex(&mut self, rect: Rect, look: &BoxLook, cut: Cut, pitch: f32, alpha: u8) {
        let params = BoxParams::new(look, rect, cut, pitch, self.scale, self.grain);
        self.list.painted(params.sided(self.side), alpha);
    }

    /// The colour of the player's side: that of the line along the top of every box that has one
    /// ([`BoxLook::side_px`]).
    pub fn set_side(&mut self, side: Color) {
        self.side = side;
    }

    /// The places of the boxes painted as `look` this frame, in drawing order (tests).
    pub fn boxes_of(&self, look: &BoxLook) -> Vec<Rect> {
        let boxes = self.list.boxes.iter();
        boxes.filter(|b| b.is(look)).map(BoxParams::rect).collect()
    }

    /// Build picture `layer` over the whole of `rect`, cut to its shape and never stretched
    /// ([`crate::picture::cover`]), with `tint` over the team area. Does not block input.
    pub fn picture(&mut self, rect: Rect, layer: u8, tint: Color, zoom: f32, at: (f32, f32)) {
        if usize::from(layer) < self.pictures.len() {
            let uv = crate::picture::cover(self.pictures.size(), rect, zoom, at);
            self.list.picture(rect, layer, uv, tint);
        }
    }

    /// The portrait ([`Ui::set_portrait`]) over the whole of `rect`, as [`Ui::picture`] draws a picture.
    pub fn portrait(&mut self, rect: Rect, tint: Color, zoom: f32, at: (f32, f32)) {
        if !self.portrait.is_empty() {
            let uv = crate::picture::cover(self.portrait.size(), rect, zoom, at);
            self.list.portrait(rect, uv, tint);
        }
    }

    /// How many quads the panels have so far: where a part that is carried begins ([`Ui::carry`]).
    pub fn mark(&self) -> usize {
        self.list.quad_count()
    }

    /// Everything drawn since `mark` moved by `by` physical pixels and faded to `alpha` of itself
    /// ([`crate::draw::DrawList::carry`]). What takes the pointer stays where it is.
    pub fn carry(&mut self, mark: usize, by: (f32, f32), alpha: f32) {
        self.list.carry(mark, by, alpha);
    }

    /// The veil of [`crate::draw::DrawList::sweep`]: what is done of `rect` is clear. Does not block input.
    pub fn sweep(&mut self, rect: Rect, done: f32, veil: Color, hand: Color, wide: f32) {
        self.list.sweep(rect, done, veil, hand, wide);
    }

    /// [`Ui::text_face_at`] over a shadow in `shade`, `down` physical pixels lower: text on a picture or
    /// on the field. The two are one text in [`Ui::text_boxes`].
    #[allow(clippy::too_many_arguments)]
    pub fn text_shaded_at(
        &mut self,
        face: Face,
        at: (f32, f32),
        text: &str,
        px: f32,
        color: Color,
        shade: Color,
        down: f32,
    ) {
        if shade.3 == 0 {
            return self.text_face_at(face, at, text, px, color, 0.0);
        }
        // Laid out once: the letters are the quads of their shadow again, `down` higher.
        let (px, down) = (self.text_size(px), down.round());
        let first = self.list.quad_count();
        let size = self.glyphs_at(face, (at.0, at.1 + down), text, px, shade, 0.0);
        self.list.repeat(first, -down, color);
        self.note_text(at, size, text, px);
    }

    /// A panel of `size` (logical px) anchored in the window.
    pub fn panel(&mut self, anchor: Anchor, offset: (f32, f32), size: (f32, f32)) -> Rect {
        let rect = self.place(self.screen, anchor, offset, size);
        self.panel_rect(rect);
        rect
    }

    /// A solid, non-blocking rectangle.
    pub fn fill(&mut self, rect: Rect, color: Color) {
        self.list.rect(self.skin.white, rect, color);
    }

    /// Text with its top-left at `(x, y)` physical pixels, `px` physical
    /// pixels tall (em size).
    pub fn text_px_at(&mut self, x: f32, y: f32, text: &str, px: f32, color: Color) {
        self.text_spaced_at(x, y, text, px, color, 0.0);
    }

    /// [`Ui::text_px_at`] with `tracking` extra physical pixels after every character (letter
    /// spacing, WP11.17a).
    pub fn text_spaced_at(
        &mut self,
        x: f32,
        y: f32,
        text: &str,
        px: f32,
        color: Color,
        tracking: f32,
    ) {
        self.text_face_at(Face::Body, (x, y), text, px, color, tracking);
    }

    /// [`Ui::text_spaced_at`] in `face` (the theme names the face of titles and headings).
    pub fn text_face_at(
        &mut self,
        face: Face,
        (x, y): (f32, f32),
        text: &str,
        px: f32,
        color: Color,
        tracking: f32,
    ) {
        let px = self.text_size(px);
        let size = self.measure_face(face, text, px, tracking);
        self.note_text((x, y), size, text, px);
        self.glyphs_at(face, (x, y), text, px, color, tracking);
    }

    /// Remembers a drawn text for [`Ui::text_boxes`] and its kin. Blank text is not one.
    fn note_text(&mut self, (x, y): (f32, f32), (w, h): (f32, f32), text: &str, px: f32) {
        if text.trim().is_empty() {
            return;
        }
        self.smallest_text = self.smallest_text.min(px);
        self.text_boxes.push(Rect::new(x, y, w, h));
        if let Some(texts) = &mut self.texts {
            texts.push(text.to_owned());
        }
    }

    /// The glyphs of `text` alone; `px` is a size of [`Ui::text_size`]. Returns the size of the block
    /// (without the tracking).
    fn glyphs_at(
        &mut self,
        face: Face,
        (x, y): (f32, f32),
        text: &str,
        px: f32,
        color: Color,
        tracking: f32,
    ) -> (f32, f32) {
        let font = match face {
            Face::Body => &self.font,
            Face::Display => &self.display,
        };
        let (placed, size) = font.layout(text, px);
        for (i, p) in placed.into_iter().enumerate() {
            let p = crate::text::PlacedChar {
                x: p.x + i as f32 * tracking,
                ..p
            };
            let Some(slot) = self.glyphs.get(font, &mut self.atlas, p.ch, px) else {
                continue;
            };
            let r = slot.rect;
            let rect = Rect::new(
                (x + p.x).round() + slot.left,
                (y + p.baseline).round() + slot.top,
                r.w as f32,
                r.h as f32,
            );
            let uv = [
                r.x as f32,
                r.y as f32,
                (r.x + r.w) as f32,
                (r.y + r.h) as f32,
            ];
            self.list.quad(Texture::Atlas, rect, uv, color);
        }
        size
    }

    /// Text at the default size, its box anchored in `parent`. Returns the
    /// box. Text does not block input.
    pub fn text_in(
        &mut self,
        parent: Rect,
        anchor: Anchor,
        offset: (f32, f32),
        text: &str,
        color: Color,
    ) -> Rect {
        let px = self.text_px();
        let size = self.font.measure(text, px);
        let size = (size.0.ceil(), size.1.ceil());
        let rect = place_physical(parent, anchor, offset, size, self.scale);
        self.text_px_at(rect.x, rect.y, text, px, color);
        rect
    }

    /// Any textured quad.
    pub(crate) fn image(&mut self, texture: Texture, rect: Rect, uv: Uv, color: Color) {
        self.list.quad(texture, rect, uv, color);
    }

    /// A colour picture packed into the atlas with [`Atlas::add`] (the build pictures, WP11.17h):
    /// the texels of `at` drawn into `rect` as sRGB colour ([`Texture::Sprites`], like the cursors),
    /// times `color` (white = as it is; a tint colours it). Does not block input.
    pub fn sprite(&mut self, rect: Rect, at: crate::atlas::AtlasRect, color: Color) {
        let uv = [
            at.x as f32,
            at.y as f32,
            (at.x + at.w) as f32,
            (at.y + at.h) as f32,
        ];
        self.list.quad(Texture::Sprites, rect, uv, color);
    }

    // ---- widgets ----

    /// A button. `id` must be unique among this frame's widgets.
    pub fn button(&mut self, id: &str, rect: Rect, label: &str, enabled: bool) -> Response {
        self.button_ex(id, rect, label, enabled, false)
    }

    /// A button that may be the current choice (`selected`: the underline of
    /// [`ButtonState::Selected`] while it is not hovered or pressed).
    pub fn button_ex(
        &mut self,
        id: &str,
        rect: Rect,
        label: &str,
        enabled: bool,
        selected: bool,
    ) -> Response {
        let how = PlateLabel {
            selected,
            ..PlateLabel::default()
        };
        self.button_how(id, rect, label, enabled, how)
    }

    /// [`Ui::button_ex`] drawn as `how` says.
    pub fn button_how(
        &mut self,
        id: &str,
        rect: Rect,
        label: &str,
        enabled: bool,
        how: PlateLabel,
    ) -> Response {
        let key = widget_id(id);
        self.block(rect);
        let over = self.input.cursor.is_some_and(|(x, y)| rect.contains(x, y));
        let mut resp = Response::default();
        if enabled {
            if over && self.input.pressed(MouseButton::Left) {
                self.active = Some(key);
            }
            let mine = self.active == Some(key);
            resp.hovered = over && (mine || !self.input.down(MouseButton::Left));
            resp.pressed = mine && over && self.input.down(MouseButton::Left);
            if mine && self.input.released(MouseButton::Left) {
                resp.clicked = over;
                self.active = None;
            }
            // A press and a release inside one frame still counts as a click
            // and must not leave the button pressed.
            if resp.clicked {
                resp.pressed = false;
            }
        }
        let state = if !enabled {
            ButtonState::Disabled
        } else if resp.pressed {
            ButtonState::Pressed
        } else if resp.hovered {
            ButtonState::Hover
        } else if how.selected {
            ButtonState::Selected
        } else {
            ButtonState::Idle
        };
        self.button_look_ex(rect, label, state, how);
        resp
    }

    /// Draws a button in `state` (WP11.17a): the plate of the state, the state's mark, and the label.
    /// Does not block input; [`Ui::button_ex`] is the widget.
    pub fn button_look(&mut self, rect: Rect, label: &str, state: ButtonState) {
        self.button_look_ex(rect, label, state, PlateLabel::default());
    }

    /// [`Ui::button_look`] with a label size, a label colour or the underline of a current choice.
    pub fn button_look_ex(&mut self, rect: Rect, label: &str, state: ButtonState, how: PlateLabel) {
        let st = self.theme.states.clone();
        let kind = match (state, how.primary) {
            (ButtonState::Disabled, _) => PlateKind::Off,
            (ButtonState::Pressed, true) => PlateKind::PrimaryPressed,
            (ButtonState::Hover | ButtonState::Focus, true) => PlateKind::PrimaryHover,
            (_, true) => PlateKind::Primary,
            (ButtonState::Idle, _) => PlateKind::Button,
            (ButtonState::Hover | ButtonState::Focus, _) => PlateKind::Hover,
            (ButtonState::Pressed, _) => PlateKind::Pressed,
            (ButtonState::Selected | ButtonState::Lit, _) => PlateKind::Chosen,
        };
        self.plate(rect, kind);
        let px1 = |v: u16| (f32::from(v) * self.scale).round().max(1.0);
        let white = self.skin.white;
        let accent = self.accent_color();
        let seam = px1(1);
        let underline =
            state == ButtonState::Selected || (how.selected && state != ButtonState::Disabled);
        // The label first (drawn last): the hatch of a disabled plate stops at its box.
        let face = how.face.unwrap_or_default();
        let px = how.px.unwrap_or_else(|| self.text_px());
        let (text, tracking) = if label.is_empty() {
            (String::new(), 0.0)
        } else {
            self.fit_label_in(face, label, px, rect.w)
        };
        let (tw, th) = self.measure_face(face, &text, px, tracking);
        let nudge = if state == ButtonState::Pressed {
            self.scale.round().max(1.0)
        } else {
            0.0
        };
        let at = (
            (rect.x + (rect.w - tw) * 0.5).round(),
            (rect.y + (rect.h - th) * 0.5).round() + nudge,
        );
        match state {
            ButtonState::Idle | ButtonState::Selected | ButtonState::Lit => {}
            ButtonState::Hover | ButtonState::Pressed | ButtonState::Focus => {
                let w = if state == ButtonState::Pressed {
                    px1(st.pressed_bar_px)
                } else {
                    px1(st.bar_px)
                };
                self.list.rect(
                    white,
                    Rect::new(rect.x + seam, rect.y + seam, w, rect.h - 2.0 * seam),
                    if how.primary {
                        self.theme.text.ink
                    } else {
                        st.bar
                    },
                );
            }
            ButtonState::Disabled => {
                let (t, gap) = (px1(st.hatch_px), px1(st.hatch_gap_px));
                let inset = (t + seam).ceil();
                let side = (rect.h - 2.0 * inset).max(0.0);
                let n = f32::from(st.hatch_strokes);
                let x0 = rect.right() - inset - side - (n - 1.0) * gap;
                // On a narrow plate the strokes would cross the label: they stop short of its box
                // (a gap of one stroke width), so only their ends past the label show.
                let keep_out = (at.0 - t, at.0 + tw + t);
                for i in 0..st.hatch_strokes {
                    let x = x0 + f32::from(i) * gap;
                    let (a, b) = ((x, rect.bottom() - inset), (x + side, rect.y + inset));
                    for (p, q) in outside_x(a, b, keep_out, text.is_empty()) {
                        self.list.line(white, p, q, t, st.hatch);
                    }
                }
            }
        }
        if underline {
            let u = px1(st.underline_px);
            self.list.rect(
                white,
                Rect::new(
                    rect.x + seam,
                    rect.bottom() - seam - u,
                    rect.w - 2.0 * seam,
                    u,
                ),
                accent,
            );
        }
        if state == ButtonState::Focus || state == ButtonState::Lit {
            let (t, len) = (px1(st.bracket_px), px1(st.bracket_len_px));
            let len = len.min(rect.w * 0.5).min(rect.h * 0.5);
            for (cx, cy, sx, sy) in [
                (rect.x, rect.y, 1.0, 1.0),
                (rect.right(), rect.y, -1.0, 1.0),
                (rect.x, rect.bottom(), 1.0, -1.0),
                (rect.right(), rect.bottom(), -1.0, -1.0),
            ] {
                let hx = if sx > 0.0 { cx } else { cx - len };
                let vy = if sy > 0.0 { cy } else { cy - len };
                let hy = if sy > 0.0 { cy } else { cy - t };
                let vx = if sx > 0.0 { cx } else { cx - t };
                self.list.rect(white, Rect::new(hx, hy, len, t), st.bracket);
                self.list.rect(white, Rect::new(vx, vy, t, len), st.bracket);
            }
        }
        if text.is_empty() {
            return;
        }
        let colors = &self.theme.text;
        let color = if let Some(c) = how.color {
            c
        } else if state == ButtonState::Disabled {
            colors.disabled
        } else if how.primary {
            colors.ink
        } else if state == ButtonState::Idle || state == ButtonState::Selected {
            let a = u16::from(colors.label.3) * u16::from(colors.label_idle_pct) / 100;
            colors.label.with_alpha(a as u8)
        } else {
            colors.label
        };
        self.text_face_at(face, at, &text, px, color, tracking);
    }

    /// The label as the theme draws it on a plate `width` wide: upper case with letter spacing; when
    /// that does not fit, upper case without spacing; when that does not fit either, as written; and
    /// when even that is wider than the plate, as written but cut short with "..." so it fits the
    /// plate (empty when not even the dots fit).
    pub fn fit_label(&self, label: &str, px: f32, width: f32) -> (String, f32) {
        self.fit_label_in(Face::Body, label, px, width)
    }

    /// [`Ui::fit_label`] measured in `face`.
    pub fn fit_label_in(&self, face: Face, label: &str, px: f32, width: f32) -> (String, f32) {
        let ty = &self.theme.type_;
        let room = width - 2.0 * (f32::from(ty.label_pad_px) * self.scale).round();
        if !ty.label_upper {
            return (label.to_owned(), 0.0);
        }
        let upper = label.to_uppercase();
        let tracking = (self.text_size(px) * f32::from(ty.label_tracking_pct) / 100.0).round();
        if self.measure_face(face, &upper, px, tracking).0 <= room {
            return (upper, tracking);
        }
        if self.measure_face(face, &upper, px, 0.0).0 <= room {
            return (upper, 0.0);
        }
        (self.shorten_in(face, label, px, width), 0.0)
    }

    /// `text` as written when it is at most `width` wide at `px`, else its longest beginning
    /// followed by "..." that is; empty when not even "..." fits.
    pub fn shorten(&self, text: &str, px: f32, width: f32) -> String {
        self.shorten_in(Face::Body, text, px, width)
    }

    /// [`Ui::shorten`] measured in `face`.
    pub fn shorten_in(&self, face: Face, text: &str, px: f32, width: f32) -> String {
        let w = |t: &str| self.measure_face(face, t, px, 0.0).0;
        if w(text) <= width {
            return text.to_owned();
        }
        let chars: Vec<char> = text.chars().collect();
        for n in (0..chars.len()).rev() {
            let head: String = chars[..n].iter().collect();
            let cut = format!("{}...", head.trim_end());
            if w(&cut) <= width {
                return cut;
            }
        }
        String::new()
    }

    /// An invisible interactive area that blocks input and tracks a left
    /// button drag that started on it (the minimap uses it).
    pub fn area(&mut self, id: &str, rect: Rect) -> AreaResponse {
        let key = widget_id(id);
        self.block(rect);
        let over = self.input.cursor.is_some_and(|(x, y)| rect.contains(x, y));
        let mut resp = AreaResponse::default();
        if over && self.input.pressed(MouseButton::Left) && self.active.is_none() {
            self.active = Some(key);
            resp.pressed = true;
        }
        let mine = self.active == Some(key);
        resp.hovered = over && (mine || !self.input.down(MouseButton::Left));
        resp.dragging = mine && !resp.pressed && self.input.down(MouseButton::Left);
        if mine && self.input.released(MouseButton::Left) {
            resp.released = true;
            self.active = None;
        }
        if resp.pressed || resp.dragging {
            resp.cursor = self.input.cursor;
        }
        resp
    }
}

/// The parts of the segment `a`-`b` whose x lies outside `keep_out` (`(from, to)`); the whole
/// segment when `nothing` is to be kept out. A segment along y only is kept or dropped whole.
fn outside_x(
    a: (f32, f32),
    b: (f32, f32),
    keep_out: (f32, f32),
    nothing: bool,
) -> Vec<((f32, f32), (f32, f32))> {
    if nothing || b.0 <= keep_out.0 || a.0 >= keep_out.1 {
        return vec![(a, b)];
    }
    let dx = b.0 - a.0;
    if dx.abs() < 1e-3 {
        return Vec::new();
    }
    let at = |x: f32| {
        let t = ((x - a.0) / dx).clamp(0.0, 1.0);
        (a.0 + t * dx, a.1 + t * (b.1 - a.1))
    };
    let mut out = Vec::new();
    if a.0 < keep_out.0 {
        out.push((a, at(keep_out.0)));
    }
    if b.0 > keep_out.1 {
        out.push((at(keep_out.1), b));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (u32, u32) = (800, 600);
    const BTN: Rect = Rect::new(100.0, 100.0, 120.0, 30.0);

    fn at(x: f32, y: f32) -> UiInput {
        UiInput {
            cursor: Some((x, y)),
            ..UiInput::default()
        }
    }

    fn press(mut i: UiInput, b: MouseButton) -> UiInput {
        i.pressed[b as usize] = true;
        i.down[b as usize] = true;
        i
    }

    fn hold(mut i: UiInput, b: MouseButton) -> UiInput {
        i.down[b as usize] = true;
        i
    }

    fn release(mut i: UiInput, b: MouseButton) -> UiInput {
        i.released[b as usize] = true;
        i
    }

    /// One frame with a single button; returns its response.
    fn frame(ui: &mut Ui, input: UiInput) -> Response {
        ui.begin_frame(input, SCREEN, 1.0);
        let r = ui.button("go", BTN, "Go", true);
        ui.end_frame();
        r
    }

    #[test]
    fn hover_press_click_cycle() {
        let mut ui = Ui::new(UiConfig::default());
        assert_eq!(frame(&mut ui, at(10.0, 10.0)), Response::default());
        let r = frame(&mut ui, at(150.0, 110.0));
        assert!(r.hovered && !r.pressed && !r.clicked);
        let r = frame(&mut ui, press(at(150.0, 110.0), MouseButton::Left));
        assert!(r.hovered && r.pressed && !r.clicked);
        let r = frame(&mut ui, hold(at(150.0, 110.0), MouseButton::Left));
        assert!(r.pressed && !r.clicked);
        let r = frame(&mut ui, release(at(150.0, 110.0), MouseButton::Left));
        assert!(r.clicked && !r.pressed);
        let r = frame(&mut ui, at(150.0, 110.0));
        assert!(r.hovered && !r.clicked, "one click only");
    }

    #[test]
    fn releasing_outside_cancels_the_click() {
        let mut ui = Ui::new(UiConfig::default());
        frame(&mut ui, press(at(150.0, 110.0), MouseButton::Left));
        let away = hold(at(400.0, 400.0), MouseButton::Left);
        let r = frame(&mut ui, away);
        assert!(
            !r.pressed && !r.hovered,
            "pressed look only while the cursor is over it"
        );
        let r = frame(&mut ui, release(at(400.0, 400.0), MouseButton::Left));
        assert!(!r.clicked);
        // And the next frame nothing is stuck.
        let r = frame(&mut ui, at(150.0, 110.0));
        assert!(r.hovered && !r.pressed);
    }

    #[test]
    fn pressing_elsewhere_and_releasing_over_the_button_is_not_a_click() {
        let mut ui = Ui::new(UiConfig::default());
        frame(&mut ui, press(at(400.0, 400.0), MouseButton::Left));
        let r = frame(&mut ui, hold(at(150.0, 110.0), MouseButton::Left));
        assert!(
            !r.pressed && !r.hovered,
            "not hot while another press is active"
        );
        let r = frame(&mut ui, release(at(150.0, 110.0), MouseButton::Left));
        assert!(!r.clicked);
    }

    /// A menu over the game (WP11.5a): the game's button is declared with an input that sees nothing,
    /// the menu's with the real one; a click on the spot where both lie goes to the menu's widget
    /// only, and a click on empty window is blocked by `block_rect` without drawing anything.
    #[test]
    fn a_blind_input_then_the_real_one_lets_only_the_later_widgets_react() {
        let mut ui = Ui::new(UiConfig::default());
        let menu_btn = Rect::new(300.0, 300.0, 100.0, 30.0);
        let click = release(at(150.0, 110.0), MouseButton::Left);
        let frame = |ui: &mut Ui, input: UiInput| {
            ui.begin_frame(input, SCREEN, 1.0);
            ui.set_input(UiInput::default());
            let game = ui.button("game", BTN, "Game", true);
            ui.set_input(input);
            ui.block_rect(Rect::new(0.0, 0.0, 800.0, 600.0));
            let menu = ui.button("menu", menu_btn, "Menu", true);
            ui.end_frame();
            (game, menu)
        };
        frame(&mut ui, press(at(150.0, 110.0), MouseButton::Left));
        let (game, menu) = frame(&mut ui, click);
        assert!(!game.clicked && !game.hovered && !menu.clicked);
        assert!(
            ui.pointer_over_ui(),
            "the whole window is blocked, the game gets no click"
        );
        // The menu's own button works.
        frame(&mut ui, press(at(350.0, 310.0), MouseButton::Left));
        let (_, menu) = frame(&mut ui, release(at(350.0, 310.0), MouseButton::Left));
        assert!(menu.clicked);
        // Without the blocker a click on empty window is not the UI's.
        ui.begin_frame(at(700.0, 500.0), SCREEN, 1.0);
        ui.end_frame();
        assert!(!ui.pointer_over_ui());
    }

    #[test]
    fn a_press_and_release_in_one_frame_is_a_click() {
        let mut ui = Ui::new(UiConfig::default());
        let mut input = press(at(150.0, 110.0), MouseButton::Left);
        input.down[0] = false;
        input.released[0] = true;
        let r = frame(&mut ui, input);
        assert!(r.clicked && !r.pressed);
    }

    #[test]
    fn a_disabled_button_does_nothing_but_still_blocks() {
        let mut ui = Ui::new(UiConfig::default());
        let input = press(at(150.0, 110.0), MouseButton::Left);
        ui.begin_frame(input, SCREEN, 1.0);
        let r = ui.button("go", BTN, "Go", false);
        ui.end_frame();
        assert_eq!(r, Response::default());
        assert!(ui.press_consumed(MouseButton::Left));
    }

    #[test]
    fn a_press_over_a_button_is_consumed_and_the_release_passes() {
        let mut ui = Ui::new(UiConfig::default());
        let raw = press(at(150.0, 110.0), MouseButton::Left);
        frame(&mut ui, raw);
        assert!(ui.pointer_over_ui() && ui.press_consumed(MouseButton::Left));
        assert!(ui.button_captured(MouseButton::Left));
        let game = ui.filter_for_game(&raw);
        assert!(
            !game.pressed(MouseButton::Left),
            "the game does not see the press"
        );
        assert!(!game.down(MouseButton::Left), "nor the hold");

        let raw = release(at(150.0, 110.0), MouseButton::Left);
        frame(&mut ui, raw);
        let game = ui.filter_for_game(&raw);
        assert!(
            game.released(MouseButton::Left),
            "the release always reaches the game"
        );
        assert!(
            !ui.button_captured(MouseButton::Left),
            "capture ends with the release"
        );
    }

    #[test]
    fn a_press_outside_the_ui_reaches_the_game_and_keeps_going_over_it() {
        let mut ui = Ui::new(UiConfig::default());
        let raw = press(at(400.0, 400.0), MouseButton::Middle);
        frame(&mut ui, raw);
        let game = ui.filter_for_game(&raw);
        assert!(game.pressed(MouseButton::Middle) && game.down(MouseButton::Middle));
        // The drag moves over the button: still the game's.
        let raw = hold(at(150.0, 110.0), MouseButton::Middle);
        frame(&mut ui, raw);
        assert!(!ui.press_consumed(MouseButton::Middle));
        assert!(ui.filter_for_game(&raw).down(MouseButton::Middle));
    }

    #[test]
    fn a_drag_that_started_on_the_ui_stays_captured_off_it() {
        let mut ui = Ui::new(UiConfig::default());
        frame(&mut ui, press(at(150.0, 110.0), MouseButton::Middle));
        let raw = hold(at(500.0, 500.0), MouseButton::Middle);
        frame(&mut ui, raw);
        assert!(ui.button_captured(MouseButton::Middle));
        assert!(!ui.filter_for_game(&raw).down(MouseButton::Middle));
    }

    #[test]
    fn a_focus_loss_release_ends_the_capture() {
        // The engine releases everything on focus loss: down turns false
        // without the cursor being over anything.
        let mut ui = Ui::new(UiConfig::default());
        frame(&mut ui, press(at(150.0, 110.0), MouseButton::Left));
        let mut lost = UiInput::default();
        lost.released[0] = true;
        frame(&mut ui, lost);
        assert!(!ui.button_captured(MouseButton::Left));
        assert!(ui.filter_for_game(&lost).released(MouseButton::Left));
    }

    #[test]
    fn the_wheel_over_the_ui_is_consumed_elsewhere_it_passes() {
        let mut ui = Ui::new(UiConfig::default());
        let mut raw = at(150.0, 110.0);
        raw.wheel = 2.0;
        frame(&mut ui, raw);
        assert!(ui.wheel_consumed());
        assert_eq!(ui.filter_for_game(&raw).wheel, 0.0);
        let mut raw = at(500.0, 500.0);
        raw.wheel = 2.0;
        frame(&mut ui, raw);
        assert!(!ui.wheel_consumed());
        assert_eq!(ui.filter_for_game(&raw).wheel, 2.0);
        // A frame without wheel movement over the UI consumes nothing.
        frame(&mut ui, at(150.0, 110.0));
        assert!(!ui.wheel_consumed());
    }

    #[test]
    fn panels_block_like_buttons_and_text_does_not() {
        let mut ui = Ui::new(UiConfig::default());
        ui.begin_frame(at(30.0, 12.0), SCREEN, 1.0);
        let bar = ui.panel(Anchor::TopLeft, (0.0, 0.0), (200.0, 40.0));
        ui.text_in(
            Rect::new(300.0, 300.0, 100.0, 20.0),
            Anchor::TopLeft,
            (0.0, 0.0),
            "free",
            Color::WHITE,
        );
        ui.end_frame();
        assert!(bar.contains(30.0, 12.0));
        assert!(ui.pointer_over_ui());
        assert!(ui.blocks_pointer_at(10.0, 10.0));
        assert!(!ui.blocks_pointer_at(310.0, 305.0), "text is not a blocker");
    }

    #[test]
    fn area_tracks_a_drag_that_leaves_it() {
        let mut ui = Ui::new(UiConfig::default());
        let area = Rect::new(600.0, 400.0, 150.0, 150.0);
        let run = |ui: &mut Ui, input: UiInput| {
            ui.begin_frame(input, SCREEN, 1.0);
            let r = ui.area("mini", area);
            ui.end_frame();
            r
        };
        let r = run(&mut ui, press(at(650.0, 450.0), MouseButton::Left));
        assert!(r.pressed && !r.dragging && r.cursor == Some((650.0, 450.0)));
        let r = run(&mut ui, hold(at(900.0, 700.0), MouseButton::Left));
        assert!(
            !r.pressed && r.dragging && !r.hovered,
            "outside the area, still dragging"
        );
        assert_eq!(r.cursor, Some((900.0, 700.0)));
        let r = run(&mut ui, release(at(900.0, 700.0), MouseButton::Left));
        assert!(r.released && !r.dragging);
        let r = run(&mut ui, at(900.0, 700.0));
        assert!(!r.dragging && r.cursor.is_none());
    }

    #[test]
    fn dpi_scale_changes_layout_and_text_size() {
        let mut ui = Ui::new(UiConfig::default());
        ui.begin_frame(UiInput::default(), SCREEN, 2.0);
        assert_eq!(ui.scale(), 2.0);
        let r = ui.place(ui.screen(), Anchor::BottomRight, (8.0, 8.0), (100.0, 50.0));
        assert_eq!(
            r,
            Rect::new(800.0 - 200.0 - 16.0, 600.0 - 100.0 - 16.0, 200.0, 100.0)
        );
        assert_eq!(ui.text_px(), 28.0);
        let wide = ui.measure("Hello").0;
        ui.begin_frame(UiInput::default(), SCREEN, 1.0);
        assert!((wide / ui.measure("Hello").0 - 2.0).abs() < 0.1);
    }

    #[test]
    fn widget_ids_are_stable_and_distinct() {
        assert_eq!(widget_id("a"), widget_id("a"));
        assert_ne!(widget_id("a"), widget_id("b"));
        assert_ne!(widget_id(""), widget_id("a"));
    }

    /// The quads of a draw list as corner positions (rounded), sorted: the shapes, without colour.
    fn shapes(list: &DrawList) -> Vec<[i32; 8]> {
        let mut out: Vec<[i32; 8]> = list
            .vertices
            .chunks_exact(4)
            .map(|q| {
                let mut a = [0; 8];
                for (i, v) in q.iter().enumerate() {
                    a[2 * i] = (v.pos[0] * 4.0).round() as i32;
                    a[2 * i + 1] = (v.pos[1] * 4.0).round() as i32;
                }
                a
            })
            .collect();
        out.sort_unstable();
        out
    }

    /// WP11.17a: every button state differs from every other in its shapes, not only in colour
    /// (a colour-blind player, or a grey screenshot, still tells them apart).
    #[test]
    fn every_button_state_has_a_mark_besides_its_colour() {
        let looks: Vec<(ButtonState, Vec<[i32; 8]>)> = ButtonState::ALL
            .iter()
            .map(|&state| {
                let mut ui = Ui::new(UiConfig::default());
                ui.begin_frame(UiInput::default(), SCREEN, 1.0);
                ui.button_look(Rect::new(100.0, 100.0, 300.0, 40.0), "Settings", state);
                (state, shapes(ui.draw_list()))
            })
            .collect();
        for (i, (a, sa)) in looks.iter().enumerate() {
            for (b, sb) in &looks[i + 1..] {
                assert_ne!(sa, sb, "{a:?} and {b:?} differ only in colour");
            }
        }
        // And the widget picks the state's look: a disabled button draws the hatch.
        let mut ui = Ui::new(UiConfig::default());
        ui.begin_frame(UiInput::default(), SCREEN, 1.0);
        ui.button("b", Rect::new(100.0, 100.0, 300.0, 40.0), "Settings", false);
        let disabled = looks
            .iter()
            .find(|(s, _)| *s == ButtonState::Disabled)
            .unwrap();
        assert_eq!(shapes(ui.draw_list()), disabled.1);
        ui.begin_frame(UiInput::default(), SCREEN, 1.0);
        ui.button_ex(
            "b",
            Rect::new(100.0, 100.0, 300.0, 40.0),
            "Settings",
            true,
            true,
        );
        let selected = looks
            .iter()
            .find(|(s, _)| *s == ButtonState::Selected)
            .unwrap();
        assert_eq!(shapes(ui.draw_list()), selected.1);
    }

    /// Fix round of WP11.17a: a current choice under the cursor or pressed keeps its underline (the
    /// hover look used to hide it), a disabled one does not draw it.
    #[test]
    fn a_current_choice_keeps_its_underline_when_hovered_or_pressed() {
        let underlines = |ui: &Ui| {
            let a = ui.accent_color();
            ui.draw_list()
                .vertices
                .chunks_exact(4)
                .filter(|q| {
                    q[0].color == [a.0, a.1, a.2, a.3]
                        && (q[2].pos[1] - (BTN.bottom() - 1.0)).abs() < 0.01
                        && (q[2].pos[0] - q[0].pos[0] - (BTN.w - 2.0)).abs() < 0.01
                })
                .count()
        };
        let mut ui = Ui::new(UiConfig::default());
        for (input, enabled, want) in [
            (at(10.0, 10.0), true, 1),
            (at(150.0, 110.0), true, 1),
            (press(at(150.0, 110.0), MouseButton::Left), true, 1),
            (at(150.0, 110.0), false, 0),
        ] {
            ui.begin_frame(input, SCREEN, 1.0);
            ui.button_ex("go", BTN, "Go", enabled, true);
            assert_eq!(underlines(&ui), want, "{input:?} enabled {enabled}");
            ui.end_frame();
        }
    }

    /// Fix round of WP11.17a: on a disabled plate too narrow for label and hatch side by side,
    /// the hatch strokes stop short of the label's box; on a wide plate they are whole.
    #[test]
    fn the_hatch_never_crosses_the_label() {
        let mut ui = Ui::new(UiConfig::default());
        for (w, whole) in [(60.0, false), (300.0, true)] {
            ui.begin_frame(UiInput::default(), SCREEN, 1.0);
            let rect = Rect::new(100.0, 100.0, w, 24.0);
            ui.button_look(rect, "Repair", ButtonState::Disabled);
            let label = ui.text_boxes()[0];
            let h = ui.theme().states.hatch;
            let strokes: Vec<_> = ui
                .draw_list()
                .vertices
                .chunks_exact(4)
                .filter(|q| q[0].color == [h.0, h.1, h.2, h.3])
                .collect();
            assert!(!strokes.is_empty(), "{w}: a disabled plate keeps a mark");
            for q in &strokes {
                for v in q.iter() {
                    assert!(
                        v.pos[0] <= label.x || v.pos[0] >= label.right(),
                        "{w}: a stroke at x {} crosses the label {label:?}",
                        v.pos[0]
                    );
                }
            }
            let n = usize::from(ui.theme().states.hatch_strokes);
            assert_eq!(strokes.len() == n, whole, "{w}: {} pieces", strokes.len());
        }
    }

    /// WP11.17a: a state's look stays inside the button (no mark spills over a neighbour).
    #[test]
    fn every_state_mark_stays_inside_the_button() {
        let rect = Rect::new(100.0, 100.0, 300.0, 40.0);
        for state in ButtonState::ALL {
            let mut ui = Ui::new(UiConfig::default());
            ui.begin_frame(UiInput::default(), SCREEN, 1.0);
            ui.button_look(rect, "Settings", state);
            for v in &ui.draw_list().vertices {
                let (x, y) = (v.pos[0], v.pos[1]);
                assert!(
                    x >= rect.x - 1.0 && x <= rect.right() + 1.0,
                    "{state:?}: x {x}"
                );
                assert!(
                    y >= rect.y - 1.0 && y <= rect.bottom() + 1.0,
                    "{state:?}: y {y}"
                );
            }
        }
    }

    /// WP11.17a: no text is drawn under 12 physical pixels, at any UI scale.
    #[test]
    fn no_text_is_drawn_under_the_floor_at_any_scale() {
        for scale in [0.5_f32, 0.75, 1.0, 1.25, 2.0] {
            let mut ui = Ui::new(UiConfig {
                scale,
                ..UiConfig::default()
            });
            ui.begin_frame(UiInput::default(), SCREEN, 1.0);
            ui.text_px_at(0.0, 0.0, "tiny", 8.0 * scale, Color::WHITE);
            let r = ui.panel(Anchor::Center, (0.0, 0.0), (200.0, 40.0));
            ui.text_in(r, Anchor::Left, (4.0, 0.0), "body", Color::WHITE);
            ui.button("b", Rect::new(0.0, 100.0, 120.0, 30.0), "Go", true);
            assert!(
                ui.smallest_text_px() >= 12.0,
                "scale {scale}: {}",
                ui.smallest_text_px()
            );
            assert!(ui.text_px() >= 12.0);
            assert_eq!(ui.measure_px("tiny", 6.0), ui.measure_px("tiny", 12.0));
        }
        assert_eq!(Theme::embedded().type_.min_text_px, 12);
    }

    /// WP11.17a: labels are upper case and spaced while they fit, plain when they do not.
    #[test]
    fn a_label_is_spaced_upper_case_while_it_fits() {
        let ui = Ui::new(UiConfig::default());
        let (text, tracking) = ui.fit_label("Load game", 14.0, 300.0);
        assert_eq!(text, "LOAD GAME");
        assert_eq!(tracking, 1.0, "6 % of 14 px, rounded");
        let (text, tracking) = ui.fit_label("Match against the computer", 14.0, 200.0);
        assert_eq!(tracking, 0.0);
        assert_eq!(text, "Match against the computer", "too wide even unspaced");
        // Wider than the plate even as written: cut short with dots, and the cut fits.
        let (text, tracking) = ui.fit_label("Match against the computer", 14.0, 120.0);
        assert_eq!(tracking, 0.0);
        assert!(text.ends_with("...") && text.starts_with("Match"), "{text}");
        assert!(ui.measure_px(&text, 14.0).0 <= 120.0);
        assert_eq!(ui.shorten("Go", 14.0, 4.0), "", "not even the dots fit");
    }

    /// WP11.17a: the atlas is 1024 texels wide; a fresh UI (a white texel) starts
    /// at 1024 x 128, 512 KiB.
    #[test]
    fn the_atlas_is_1024_wide_and_a_fresh_ui_takes_512_kib() {
        let ui = Ui::new(UiConfig::default());
        assert_eq!(crate::atlas::WIDTH, 1024);
        assert_eq!((ui.atlas().width(), ui.atlas().height()), (1024, 128));
        assert_eq!(ui.atlas().pixels().len(), 512 * 1024);
    }

    /// A shaded text is its shadow and then the same letters on top: the quads of the two texts drawn one
    /// after the other, but one text for [`Ui::text_boxes`]. Without a shade it is the plain text.
    #[test]
    fn a_shaded_text_is_the_shadow_and_the_letters_as_one_text() {
        let (ink, shade) = (Color(240, 207, 134, 255), Color(0, 0, 0, 150));
        let (face, words, at) = (Face::Display, "Cost: 1,184", (20.4, 30.6));
        let draw = |f: &dyn Fn(&mut Ui)| {
            let mut ui = Ui::new(UiConfig::default());
            ui.begin_frame(UiInput::default(), (400, 200), 1.0);
            f(&mut ui);
            ui
        };
        let one = draw(&|ui| ui.text_shaded_at(face, at, words, 18.0, ink, shade, 2.0));
        let two = draw(&|ui| {
            ui.text_face_at(face, (at.0, at.1 + 2.0), words, 18.0, shade, 0.0);
            ui.text_face_at(face, at, words, 18.0, ink, 0.0);
        });
        // Ten glyphs (the space has none), each twice.
        assert_eq!(one.list.quad_count(), 20);
        assert_eq!(one.list.vertices, two.list.vertices);
        assert_eq!(one.list.indices, two.list.indices);
        assert_eq!(one.text_boxes(), &two.text_boxes()[1..]);
        let clear = draw(&|ui| {
            ui.text_shaded_at(face, at, words, 18.0, ink, Color::TRANSPARENT, 2.0);
        });
        assert_eq!(clear.list.vertices[..], two.list.vertices[40..]);
    }
}
