//! What the HUD is made of (WP11.17m-1, `docs/rules/hud.md`, "Material"): `assets/config/hud_material.ron`,
//! a named box look for every part ([`sf_ui::BoxLook`]), the grain and the inks. The numbers are the
//! file's; this reads and checks them, and draws the few things more than one block needs (a text with
//! its shadow, a bar). Where the parts stand is [`crate::hud_layout`].
//!
//! The menus do not use it: they keep the plates of `ui_theme.ron`.

use serde::Deserialize;
use sf_data::units::Faction;
use sf_ui::{BoxLook, Color, Cut, Face, Fitting, GrainLook, Rect, Sign, Ui};

/// The shipped file, compiled in, like the other tables.
pub const EMBEDDED_HUD_MATERIAL: &str = include_str!("../../../assets/config/hud_material.ron");

/// The colours of the texts and signs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ink {
    /// Main text.
    pub bone: Color,
    /// Second text.
    pub dim: Color,
    /// A thing that cannot be used.
    pub off: Color,
    /// The one accent: a price, a button that is on.
    pub brass: Color,
    /// The lit figures of the credits, the same when they are short, the ones that are out, and the
    /// strength of the light round the lit ones (alpha).
    pub credits: Color,
    pub credits_short: Color,
    pub lamp_off: Color,
    pub lamp_glow: u8,
    /// The figures and the bolt of the power gauge; a thing that goes slowly.
    pub gauge: Color,
    pub amber: Color,
    /// The text of an alert.
    pub alert: Color,
    /// What cannot be paid or waits.
    pub rust: Color,
    /// The figures on a picture.
    pub figure: Color,
    /// The shadow under a text, and how far down it lies.
    pub shade: Color,
    pub shade_down_px: u16,
}

/// Which part of a picture a frame shows ([`sf_ui::picture::cover`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Framing {
    pub zoom_pct: u16,
    /// The point of the picture in the middle of the frame, permille.
    pub at: (u16, u16),
}

impl Framing {
    pub fn zoom(&self) -> f32 {
        f32::from(self.zoom_pct) / 100.0
    }

    pub fn point(&self) -> (f32, f32) {
        (f32::from(self.at.0) / 1000.0, f32::from(self.at.1) / 1000.0)
    }
}

/// The paint of the frames by the side the player has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sides {
    pub meridian: Color,
    pub veyran: Color,
    /// Nobody's side: plain steel.
    pub neutral: Color,
}

impl Sides {
    /// The paint of `faction`.
    pub fn of(&self, faction: Faction) -> Color {
        match faction {
            Faction::Meridian => self.meridian,
            Faction::Veyran => self.veyran,
            Faction::Neutral => self.neutral,
        }
    }
}

/// Where the straps and the seam of each block lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fittings {
    pub map: Fitting,
    pub selection: Fitting,
    pub deck: Fitting,
    pub centre: Fitting,
}

/// The veil over what is still to be built, and the glow at its edge (WP11.17m-4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sweep {
    pub veil: Color,
    /// The glow behind the edge while it turns, and while it stands still.
    pub hand: Color,
    pub held: Color,
    /// How far the glow reaches back, logical pixels.
    pub hand_px: u8,
}

impl Sweep {
    /// Over `rect`, `permille` along; `held` = it does not advance.
    pub fn draw(&self, ui: &mut Ui, rect: Rect, permille: u16, held: bool) {
        let hand = if held { self.held } else { self.hand };
        let wide = f32::from(self.hand_px) * ui.scale();
        ui.sweep(rect, f32::from(permille) / 1000.0, self.veil, hand, wide);
    }
}

/// The materials of the HUD, by what they are for.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HudMaterial {
    pub grain: GrainLook,
    pub sides: Sides,
    pub block: BoxLook,
    /// A plate mounted on a block, and the plate at the top.
    pub mount: BoxLook,
    pub centre: BoxLook,
    /// The cell of a control group.
    pub group_cell: BoxLook,
    pub group_hover: BoxLook,
    pub group_empty: BoxLook,
    /// The dark screen under the credits and the power, and the segments of the power.
    pub display: BoxLook,
    pub gauge_off: BoxLook,
    pub gauge_on: BoxLook,
    pub gauge_low: BoxLook,
    /// The frame of a compact HUD against that of a full one.
    pub frame_compact_pct: u16,
    pub fittings: Fittings,
    pub well: BoxLook,
    pub well_edge: BoxLook,
    pub map_edge: BoxLook,
    pub tile: BoxLook,
    pub tile_foot: BoxLook,
    pub tile_strip: BoxLook,
    pub tile_price: BoxLook,
    pub tile_edge: BoxLook,
    pub tile_hover: BoxLook,
    pub tile_unpaid: BoxLook,
    pub tile_chosen: BoxLook,
    /// Over a tile that is being built.
    pub tile_sweep: Sweep,
    /// Behind the word on the chosen structure.
    pub tile_place: BoxLook,
    pub chip: BoxLook,
    pub button: BoxLook,
    pub button_hover: BoxLook,
    pub button_on: BoxLook,
    pub button_dead: BoxLook,
    pub tab: BoxLook,
    pub tab_hover: BoxLook,
    pub tab_on: BoxLook,
    pub tab_off: BoxLook,
    pub foot: BoxLook,
    /// Height of the brass foot of the shown tab and of a button that is on.
    pub foot_px: u16,
    pub bar_bed: BoxLook,
    pub bar_good: BoxLook,
    pub bar_mid: BoxLook,
    pub bar_low: BoxLook,
    pub tile_bar_bed: BoxLook,
    pub scroll_thumb: BoxLook,
    pub tooltip: BoxLook,
    pub text_plate: BoxLook,
    pub alert_plate: BoxLook,
    pub notice: BoxLook,
    pub ink: Ink,
    pub tile_framing: Framing,
    pub portrait_framing: Framing,
}

impl HudMaterial {
    /// Every box look with its name in the file.
    pub fn boxes(&self) -> [(&'static str, &BoxLook); 42] {
        [
            ("block", &self.block),
            ("mount", &self.mount),
            ("centre", &self.centre),
            ("group_cell", &self.group_cell),
            ("group_hover", &self.group_hover),
            ("group_empty", &self.group_empty),
            ("display", &self.display),
            ("gauge_off", &self.gauge_off),
            ("gauge_on", &self.gauge_on),
            ("gauge_low", &self.gauge_low),
            ("well", &self.well),
            ("well_edge", &self.well_edge),
            ("map_edge", &self.map_edge),
            ("tile", &self.tile),
            ("tile_foot", &self.tile_foot),
            ("tile_strip", &self.tile_strip),
            ("tile_price", &self.tile_price),
            ("tile_edge", &self.tile_edge),
            ("tile_hover", &self.tile_hover),
            ("tile_unpaid", &self.tile_unpaid),
            ("tile_chosen", &self.tile_chosen),
            ("tile_place", &self.tile_place),
            ("chip", &self.chip),
            ("button", &self.button),
            ("button_hover", &self.button_hover),
            ("button_on", &self.button_on),
            ("button_dead", &self.button_dead),
            ("tab", &self.tab),
            ("tab_hover", &self.tab_hover),
            ("tab_on", &self.tab_on),
            ("tab_off", &self.tab_off),
            ("foot", &self.foot),
            ("bar_bed", &self.bar_bed),
            ("bar_good", &self.bar_good),
            ("bar_mid", &self.bar_mid),
            ("bar_low", &self.bar_low),
            ("tile_bar_bed", &self.tile_bar_bed),
            ("scroll_thumb", &self.scroll_thumb),
            ("tooltip", &self.tooltip),
            ("text_plate", &self.text_plate),
            ("alert_plate", &self.alert_plate),
            ("notice", &self.notice),
        ]
    }

    /// Reads and checks the file. The error says what is wrong.
    pub fn parse(text: &str) -> Result<HudMaterial, String> {
        let m: HudMaterial = ron::from_str(text).map_err(|e| e.to_string())?;
        m.grain.check()?;
        for (name, look) in m.boxes() {
            look.check(name)?;
        }
        if m.tile_sweep.hand_px > 32 || m.tile_sweep.veil.3 == 255 {
            return Err("tile_sweep: hand_px at most 32, a veil that shows the picture".into());
        }
        if !(50..=100).contains(&m.frame_compact_pct) {
            return Err("frame_compact_pct must be 50 to 100".into());
        }
        let f = &m.fittings;
        for (name, fitting) in [
            ("map", f.map),
            ("selection", f.selection),
            ("deck", f.deck),
            ("centre", f.centre),
        ] {
            fitting.check(&format!("fittings.{name}"))?;
        }
        if m.foot_px == 0 || m.foot_px > 6 {
            return Err("foot_px must be 1 to 6".into());
        }
        for (name, f) in [
            ("tile_framing", m.tile_framing),
            ("portrait_framing", m.portrait_framing),
        ] {
            if !(100..=300).contains(&f.zoom_pct) || f.at.0 > 1000 || f.at.1 > 1000 {
                return Err(format!(
                    "{name}: a zoom of 100 to 300 percent, a point within 1000 permille"
                ));
            }
        }
        let i = &m.ink;
        for (name, c) in [
            ("bone", i.bone),
            ("dim", i.dim),
            ("off", i.off),
            ("brass", i.brass),
            ("credits", i.credits),
            ("credits_short", i.credits_short),
            ("gauge", i.gauge),
            ("amber", i.amber),
            ("alert", i.alert),
            ("rust", i.rust),
            ("figure", i.figure),
        ] {
            if c.3 != 255 {
                return Err(format!("ink.{name} must be opaque"));
            }
        }
        Ok(m)
    }

    /// The shipped materials. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> HudMaterial {
        HudMaterial::parse(EMBEDDED_HUD_MATERIAL)
            .unwrap_or_else(|e| panic!("assets/config/hud_material.ron: {e}"))
    }

    /// The fill of a health bar at `permille`, by the thresholds of `production_look.ron`
    /// (`mid_permille`, `low_permille`).
    pub fn health(&self, permille: u16, (mid, low): (u16, u16)) -> &BoxLook {
        if permille < low {
            &self.bar_low
        } else if permille < mid {
            &self.bar_mid
        } else {
            &self.bar_good
        }
    }
}

/// The materials in use; `None` until they are asked for.
static MATERIAL: std::sync::RwLock<Option<&'static HudMaterial>> = std::sync::RwLock::new(None);

/// The materials in use: the shipped ones, or the last file that was read again ([`reload`]).
pub fn shipped() -> &'static HudMaterial {
    let now = *MATERIAL.read().unwrap_or_else(|e| e.into_inner());
    now.unwrap_or_else(|| {
        let mut slot = MATERIAL.write().unwrap_or_else(|e| e.into_inner());
        slot.get_or_insert_with(|| Box::leak(Box::new(HudMaterial::embedded())))
    })
}

/// Takes `text` as the materials from now on (the live reload of a debug build, the picture tests). A
/// wrong file changes nothing. The grain stays the one the atlas holds. Each reload keeps its few
/// kilobytes until the game ends, so that what is drawn may hold on to a look.
pub fn reload(text: &str) -> Result<(), String> {
    let read: &'static HudMaterial = Box::leak(Box::new(HudMaterial::parse(text)?));
    *MATERIAL.write().unwrap_or_else(|e| e.into_inner()) = Some(read);
    Ok(())
}

/// A plate of the HUD (`look`: a block, a mount, the plate at the top) in its steel frame, `compact` for
/// the small set of sizes.
pub fn framed_block(
    ui: &mut Ui,
    rect: Rect,
    look: &BoxLook,
    cut: Cut,
    fitting: &Fitting,
    compact: bool,
) {
    let size = match compact {
        true => f32::from(shipped().frame_compact_pct) / 100.0,
        false => 1.0,
    };
    ui.framed(rect, look, cut, fitting, size);
}

/// The face of every text of the HUD.
pub const FACE: Face = Face::Display;

/// The size of `text` at `px`.
pub fn measure(ui: &Ui, text: &str, px: f32) -> (f32, f32) {
    ui.measure_face(FACE, text, px, 0.0)
}

/// `text` with its top left at `at`, over the soft dark line of the material (`ink.shade`).
pub fn write(ui: &mut Ui, at: (f32, f32), text: &str, px: f32, color: Color) {
    let ink = &shipped().ink;
    let down = (f32::from(ink.shade_down_px) * ui.scale()).round().max(1.0);
    ui.text_shaded_at(FACE, at, text, px, color, ink.shade, down);
}

/// [`write`] without the dark line: for a text on a dark ground of its own (a chip, the ground of a price), where the
/// line cannot be seen and every letter would be drawn twice.
pub fn write_flat(ui: &mut Ui, at: (f32, f32), text: &str, px: f32, color: Color) {
    ui.text_face_at(FACE, at, text, px, color, 0.0);
}

/// `sign` over `rect`, stamped in the steel: over the same dark line as a text ([`write`]).
pub fn stamp(ui: &mut Ui, sign: Sign, rect: Rect, color: Color) {
    let ink = &shipped().ink;
    let down = (f32::from(ink.shade_down_px) * ui.scale()).round().max(1.0);
    let under = Rect::new(rect.x, rect.y + down, rect.w, rect.h);
    ui.sign(sign, under, ink.shade);
    ui.sign(sign, rect, color);
}

/// The top left of a text of `size` that stands in the middle of the height of `rect`, `x` from the left
/// edge of the window. On whole pixels.
pub fn middle(rect: Rect, x: f32, size: (f32, f32)) -> (f32, f32) {
    (x.round(), (rect.y + (rect.h - size.1) * 0.5).round())
}

/// `text` in the middle of `rect`.
pub fn write_in(ui: &mut Ui, rect: Rect, text: &str, px: f32, color: Color) {
    let size = measure(ui, text, px);
    let at = middle(rect, rect.x + (rect.w - size.0) * 0.5, size);
    write(ui, at, text, px, color);
}

/// A bar in `rect`: its bed, and `permille` of it filled with `fill`, in `segments` parts (0 or 1 = a
/// whole bar). Something above nothing is at least a pixel.
pub fn bar(ui: &mut Ui, rect: Rect, permille: u16, fill: &BoxLook, segments: u32) {
    ui.painted(rect, &shipped().bar_bed, Cut::None);
    fill_bar(ui, rect, permille, fill, segments);
}

/// The filled part of [`bar`] alone.
pub fn fill_bar(ui: &mut Ui, rect: Rect, permille: u16, fill: &BoxLook, segments: u32) {
    if permille == 0 {
        return;
    }
    let w = rect.w * f32::from(permille.min(1000)) / 1000.0;
    // Down for a bar in parts: a full part does not start the next one with a sliver.
    let w = if segments > 1 { w.floor() } else { w.round() };
    let w = w.clamp(1.0, rect.w.max(1.0));
    let pitch = if segments > 1 {
        rect.w / segments as f32
    } else {
        0.0
    };
    ui.painted_ex(
        Rect::new(rect.x, rect.y, w, rect.h),
        fill,
        Cut::None,
        pitch,
        255,
    );
}

/// How many segments a health bar of `max` hit points has: one for each `each` points, never more than
/// `most` (then each stands for twice the points, and so on), at least one.
pub fn segments(max: u32, each: u16, most: u16) -> u32 {
    let mut each = u32::from(each.max(1));
    let most = u32::from(most.max(1));
    while max.div_ceil(each) > most {
        each = each.saturating_mul(2);
    }
    max.div_ceil(each).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_ui::theme::{contrast_x100, luminance_srgb};

    #[test]
    fn the_shipped_materials_read_and_their_marks_are_pinned() {
        let m = HudMaterial::embedded();
        assert_eq!((m.block.cut_px, m.centre.cut_px, m.foot_px), (14, 20, 3));
        assert_eq!((m.block.shadow_blur_px, m.block.shadow_down_px), (13, 5));
        assert_eq!(m.block.shadow, Color(0, 0, 0, 178));
        assert_eq!(m.block.line, Color(10, 9, 8, 255));
        assert_eq!((m.tile.radius_px, m.button.radius_px), (3, 3));
        assert_eq!(m.ink.bone, Color(236, 231, 216, 255));
        assert_eq!(m.ink.brass, Color(255, 223, 150, 255));
        assert_eq!(m.ink.rust, Color(248, 171, 134, 255));
        let s = m.tile_sweep;
        assert_eq!(
            (s.veil, s.hand, s.held, s.hand_px),
            (
                Color(10, 11, 8, 122),
                Color(255, 226, 170, 92),
                Color(248, 171, 134, 70),
                14
            )
        );
        // Every other number of the file at once: a changed value is looked at in the HUD pictures, then
        // pinned here again.
        let all = sf_data::pictures::file_hash(format!("{m:?}").as_bytes());
        assert_eq!(sf_data::pictures::hash_text(all), "6e5d4f1de3e2f4bd");
    }

    /// The steel of a block's frame, by literal, and the paint of each side's rim.
    #[test]
    fn the_frame_and_the_rims_of_the_sides_are_pinned() {
        let m = HudMaterial::embedded();
        let sides = Sides {
            meridian: Color(112, 40, 32, 255),
            veyran: Color(38, 69, 96, 255),
            neutral: Color(96, 95, 86, 255),
        };
        assert_eq!(m.sides, sides);
        assert_eq!(m.sides.of(Faction::Meridian), sides.meridian);
        assert_eq!(m.sides.of(Faction::Veyran), sides.veyran);
        assert_eq!(m.sides.of(Faction::Neutral), sides.neutral);
        let frame = sf_ui::Frame {
            width_px: 8,
            gusset_px: 23,
            strap_px: 13,
            rivet_tenths: 27,
            rivet_light_pct: 160,
            side: true,
            paint: Color(112, 40, 32, 255),
            steel: Color(96, 95, 86, 255),
            bare: Color(134, 127, 111, 255),
            primer: Color(42, 28, 23, 255),
            rust: Color(104, 62, 38, 255),
            primer_from: 1100,
            bare_from: (1350, 1600),
            grime_pct: 34,
            rust_pct: 85,
            rust_from: -300,
            shade_tenths: 34,
            shade_pct: 60,
        };
        assert_eq!(m.block.frame, frame);
        assert_eq!((m.mount.frame.width_px, m.mount.frame.side), (5, false));
        assert_eq!((m.centre.frame.width_px, m.centre.frame.side), (6, true));
        assert_eq!(m.frame_compact_pct, 75);
        let f = &m.fittings;
        assert_eq!(
            (f.map.straps, f.map.side_strap, f.map.seam),
            ((348, 0), 500, 800)
        );
        assert_eq!((f.selection.straps, f.selection.seam), ((327, 673), 504));
        assert_eq!(
            (f.deck.straps, f.deck.side_strap, f.deck.seam),
            ((229, 771), 500, 500)
        );
        assert_eq!(f.centre, Fitting::default());
        // Nothing but the blocks, the mounts and the plate at the top has a frame.
        let framed = |b: &&(&str, &BoxLook)| b.1.frame.width_px > 0;
        let names: Vec<&str> = m.boxes().iter().filter(framed).map(|b| b.0).collect();
        assert_eq!(names, ["block", "mount", "centre"]);
    }

    #[test]
    fn a_broken_file_is_refused() {
        let good = EMBEDDED_HUD_MATERIAL;
        let broken = |from: &str, to: &str| {
            assert!(good.contains(from), "{from}");
            HudMaterial::parse(&good.replacen(from, to, 1)).unwrap_err()
        };
        assert!(broken("foot_px: 3,\n", "foot_px: 0,\n").contains("foot_px"));
        assert!(broken("cut_px: 14,", "cut_px: 14, glitter: 1,").contains("glitter"));
        assert!(broken("brush_cell: 64", "brush_cell: 60").contains("brush_cell"));
        assert!(broken("zoom_pct: 100", "zoom_pct: 90").contains("tile_framing"));
        assert!(broken("bone: (236, 231, 216, 255)", "bone: (236, 231, 216, 80)").contains("bone"));
        assert!(broken("shadow_blur_px: 13", "shadow_blur_px: 90").contains("block"));
        assert!(broken("width_px: 8,", "width_px: 3,").contains("block.frame"));
        assert!(broken("primer_from: 1100", "primer_from: 1400").contains("block.frame"));
        assert!(broken("hand_px: 14", "hand_px: 40").contains("tile_sweep"));
        assert!(broken("seam: 800", "seam: 1000").contains("fittings.map"));
        assert!(broken("frame_compact_pct: 75", "frame_compact_pct: 40").contains("compact"));
    }

    /// Every look of the file is one of its own, so a test that looks for a box finds that part and no
    /// other.
    #[test]
    fn no_two_looks_are_the_same() {
        let m = HudMaterial::embedded();
        let all = m.boxes();
        let r = Rect::new(0.0, 0.0, 40.0, 40.0);
        for (i, (a, look)) in all.iter().enumerate() {
            let b = sf_ui::BoxParams::new(look, r, Cut::None, 0.0, 1.0, None);
            for (c, other) in &all[i + 1..] {
                assert!(!b.is(other), "{a} and {c}");
            }
        }
    }

    /// Every text of the HUD reads on the lightest place it stands on: 4.5 : 1. The lightest place of a
    /// plate is the lightest stop of its paint under its full glow and light, with the brightest grain, over
    /// white where it lets the field through: so each row of a text plate reads, not only the first. `off` is
    /// the ink of a thing that cannot be used and is not held to it.
    #[test]
    fn the_inks_read_on_the_lightest_paint() {
        let m = HudMaterial::embedded();
        let over = |top: Color, under: Color| -> Color {
            let a = f32::from(top.3) / 255.0;
            let mix = |t: u8, u: u8| (f32::from(t) * a + f32::from(u) * (1.0 - a)).round() as u8;
            Color(
                mix(top.0, under.0),
                mix(top.1, under.1),
                mix(top.2, under.2),
                255,
            )
        };
        // White under the plates that let the field through: no ground of the field is lighter.
        let field = Color::WHITE;
        // A look at its lightest: the lightest stop of its paint under its full glow, its light from above
        // and the brightest grain (two parts in five over the paint; the shader's own sum).
        let lightest = |b: &BoxLook| -> Color {
            let light = |c: &Color| luminance_srgb(over(*c, field));
            let stops = b.paint.map(|(_, c)| c);
            let top = stops
                .into_iter()
                .max_by(|a, b| light(a).total_cmp(&light(b)));
            let lit = over(b.light, over(b.glow, over(top.unwrap(), field)));
            let grain = &m.grain;
            let most = f32::from(grain.fine + grain.brush + grain.cloud) / 255.0;
            let k = 1.0 + 2.0 * most * f32::from(b.grain_pct) / 100.0;
            let up = |v: u8| (f32::from(v) * k).round().min(255.0) as u8;
            Color(up(lit.0), up(lit.1), up(lit.2), 255)
        };
        let ink = m.ink;
        for (what, text, on) in [
            ("bone on a block", ink.bone, &m.block),
            ("dim on a block", ink.dim, &m.block),
            ("brass on a block", ink.brass, &m.block),
            ("rust on a block", ink.rust, &m.block),
            ("bone on the plate at the top", ink.bone, &m.centre),
            ("bone on a button", ink.bone, &m.button),
            (
                "bone on a button under the pointer",
                ink.bone,
                &m.button_hover,
            ),
            ("bone on a button that is on", ink.bone, &m.button_on),
            ("brass on a button that is on", ink.brass, &m.button_on),
            ("bone on the shown tab", ink.bone, &m.tab_on),
            ("dim on a tab", ink.dim, &m.tab),
            ("bone on a group", ink.bone, &m.group_cell),
            ("bone on the tooltip", ink.bone, &m.tooltip),
            ("dim on the tooltip", ink.dim, &m.tooltip),
            ("rust on the tooltip", ink.rust, &m.tooltip),
            ("bone on a mission text", ink.bone, &m.text_plate),
            ("the text of an alert", ink.alert, &m.alert_plate),
            ("bone on a notice", ink.bone, &m.notice),
            ("bone on a tile's strip", ink.bone, &m.tile_strip),
            ("brass on the ground of a price", ink.brass, &m.tile_price),
            ("rust on the ground of a price", ink.rust, &m.tile_price),
            ("the credits", ink.credits, &m.display),
            ("the credits while short", ink.credits_short, &m.display),
            ("the gauge", ink.gauge, &m.display),
            ("the gauge in low power", ink.amber, &m.display),
        ] {
            let got = contrast_x100(luminance_srgb(text), luminance_srgb(lightest(on)));
            assert!(got >= 450, "{what}: {}.{:02}:1", got / 100, got % 100);
        }
    }

    /// 1 to 20 segments: one per hundred points, and twice the points when there would be more.
    #[test]
    fn a_health_bar_has_a_segment_per_hundred_points_and_at_most_twenty() {
        for (max, want) in [
            (0, 1),
            (50, 1),
            (100, 1),
            (101, 2),
            (1800, 18),
            (2000, 20),
            (2001, 11),
            (4000, 20),
            (4001, 11),
        ] {
            assert_eq!(segments(max, 100, 20), want, "{max}");
        }
    }
}
