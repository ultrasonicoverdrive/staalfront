//! What the HUD is made of (WP11.17m-1, `docs/rules/hud.md`, "Material"): `assets/config/hud_material.ron`,
//! a named box look for every part ([`sf_ui::BoxLook`]), the grain and the inks. The numbers are the
//! file's; this reads and checks them, and draws the few things more than one block needs (a text with
//! its shadow, a bar). Where the parts stand is [`crate::hud_layout`].
//!
//! The menus do not use it: they keep the plates of `ui_theme.ron`.

use serde::Deserialize;
use sf_data::units::Faction;
use sf_ui::{BoxLook, Color, Cut, Face, GrainLook, Rect, Sign, Ui};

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
    /// What is active or chosen, and nothing else.
    pub gold: Color,
    pub price: Color,
    /// The figures of the credits, the same when they are short, and the zeros before them.
    pub credits: Color,
    pub credits_short: Color,
    pub credits_zero: Color,
    /// The figures and the sign of the power gauge: enough, tight (also a thing that goes slowly), short.
    pub power: Color,
    pub amber: Color,
    pub power_short: Color,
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

/// The line along the top of the blocks by the side the player has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sides {
    pub meridian: Color,
    pub veyran: Color,
    /// Nobody's side: grey.
    pub neutral: Color,
}

impl Sides {
    /// The line of `faction`.
    pub fn of(&self, faction: Faction) -> Color {
        match faction {
            Faction::Meridian => self.meridian,
            Faction::Veyran => self.veyran,
            Faction::Neutral => self.neutral,
        }
    }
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
    /// The same while the colour-blind set of player colours is on.
    pub sides_safe: Sides,
    pub block: BoxLook,
    /// A plate mounted on a block, and the plate at the top.
    pub mount: BoxLook,
    pub centre: BoxLook,
    /// The band behind the heading of a group.
    pub head: BoxLook,
    /// The cell of a control group: with units, under the pointer, selected now, empty.
    pub group_cell: BoxLook,
    pub group_hover: BoxLook,
    pub group_on: BoxLook,
    pub group_empty: BoxLook,
    /// The dark screen under the credits and the power, and the segments of the power.
    pub display: BoxLook,
    pub gauge_off: BoxLook,
    pub gauge_on: BoxLook,
    pub gauge_tight: BoxLook,
    pub gauge_low: BoxLook,
    pub well: BoxLook,
    pub well_edge: BoxLook,
    pub map_edge: BoxLook,
    pub tile: BoxLook,
    pub tile_foot: BoxLook,
    pub tile_strip: BoxLook,
    pub tile_price: BoxLook,
    pub tile_edge: BoxLook,
    /// The edge of a card of what is selected.
    pub card_edge: BoxLook,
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
    /// Height of the gold foot of the shown tab and of a button that is on.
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
    pub fn boxes(&self) -> [(&'static str, &BoxLook); 46] {
        [
            ("block", &self.block),
            ("mount", &self.mount),
            ("centre", &self.centre),
            ("head", &self.head),
            ("group_cell", &self.group_cell),
            ("group_hover", &self.group_hover),
            ("group_on", &self.group_on),
            ("group_empty", &self.group_empty),
            ("display", &self.display),
            ("gauge_off", &self.gauge_off),
            ("gauge_on", &self.gauge_on),
            ("gauge_tight", &self.gauge_tight),
            ("gauge_low", &self.gauge_low),
            ("well", &self.well),
            ("well_edge", &self.well_edge),
            ("map_edge", &self.map_edge),
            ("tile", &self.tile),
            ("tile_foot", &self.tile_foot),
            ("tile_strip", &self.tile_strip),
            ("tile_price", &self.tile_price),
            ("tile_edge", &self.tile_edge),
            ("card_edge", &self.card_edge),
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
            ("gold", i.gold),
            ("price", i.price),
            ("credits", i.credits),
            ("credits_short", i.credits_short),
            ("credits_zero", i.credits_zero),
            ("power", i.power),
            ("amber", i.amber),
            ("power_short", i.power_short),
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
        assert_eq!((m.block.radius_px, m.centre.cut_px, m.foot_px), (6, 16, 2));
        assert_eq!((m.block.shadow_blur_px, m.block.shadow_down_px), (13, 5));
        assert_eq!(m.block.shadow, Color(0, 0, 0, 165));
        assert_eq!(m.block.line, Color(9, 11, 13, 255));
        assert_eq!((m.tile.radius_px, m.button.radius_px), (3, 4));
        assert_eq!(m.ink.bone, Color(228, 233, 236, 255));
        assert_eq!(m.ink.gold, Color(246, 206, 132, 255));
        assert_eq!(m.ink.rust, Color(250, 164, 136, 255));
        let s = m.tile_sweep;
        assert_eq!(
            (s.veil, s.hand, s.held, s.hand_px),
            (
                Color(10, 12, 14, 122),
                Color(206, 228, 244, 80),
                Color(248, 171, 134, 70),
                14
            )
        );
        // Every other number of the file at once: a changed value is looked at in the HUD pictures, then
        // pinned here again.
        let all = sf_data::pictures::file_hash(format!("{m:?}").as_bytes());
        assert_eq!(sf_data::pictures::hash_text(all), "bff577b276faaf45");
    }

    /// The bevel of a block and the line of each side under it, by literal. A mount has the same bevel, so it
    /// and its block read as one piece, and only the blocks have the line.
    #[test]
    fn the_bevel_and_the_lines_of_the_sides_are_pinned() {
        let m = HudMaterial::embedded();
        let sides = |meridian, veyran| Sides {
            meridian,
            veyran,
            neutral: Color(153, 159, 165, 255),
        };
        assert_eq!(
            m.sides,
            sides(Color(218, 70, 56, 255), Color(72, 138, 206, 255))
        );
        assert_eq!(
            m.sides_safe,
            sides(Color(232, 118, 26, 255), Color(46, 146, 214, 255))
        );
        for s in [m.sides, m.sides_safe] {
            assert_eq!(s.of(Faction::Meridian), s.meridian);
            assert_eq!(s.of(Faction::Veyran), s.veyran);
            assert_eq!(s.of(Faction::Neutral), s.neutral);
        }
        let bevel = sf_ui::Rim {
            width_px: 3,
            top: Color(131, 138, 144, 255),
            mid: Color(89, 95, 100, 255),
            mid_px: 40,
            foot: Color(60, 65, 69, 255),
        };
        assert_eq!((m.block.rim, m.mount.rim), (bevel, bevel));
        assert_eq!((m.block.line_px, m.mount.line_px), (1, 1));
        let lined = |b: &&(&str, &BoxLook)| b.1.side_px > 0;
        let names: Vec<_> = m.boxes().iter().filter(lined).map(|b| b.0).collect();
        assert_eq!((names, m.block.side_px), (vec!["block"], 2));
    }

    /// The line of a side is seen on the panel under it: 3 : 1, as a mark that is no text, in both sets.
    #[test]
    fn the_line_of_a_side_stands_out_from_the_panel() {
        let m = HudMaterial::embedded();
        let panel = luminance_srgb(m.block.paint[0].1);
        for s in [m.sides, m.sides_safe] {
            for c in [s.meridian, s.veyran, s.neutral] {
                let got = contrast_x100(luminance_srgb(c), panel);
                assert!(got >= 300, "{c:?}: {got}");
            }
        }
    }

    #[test]
    fn a_broken_file_is_refused() {
        let good = EMBEDDED_HUD_MATERIAL;
        let broken = |from: &str, to: &str| {
            assert!(good.contains(from), "{from}");
            HudMaterial::parse(&good.replacen(from, to, 1)).unwrap_err()
        };
        assert!(broken("foot_px: 2,\n", "foot_px: 0,\n").contains("foot_px"));
        assert!(broken("cut_px: 11,", "cut_px: 11, glitter: 1,").contains("glitter"));
        assert!(broken("brush_cell: 64", "brush_cell: 60").contains("brush_cell"));
        assert!(broken("zoom_pct: 100", "zoom_pct: 90").contains("tile_framing"));
        assert!(broken("bone: (228, 233, 236, 255)", "bone: (228, 233, 236, 80)").contains("bone"));
        assert!(broken("shadow_blur_px: 13", "shadow_blur_px: 90").contains("block"));
        assert!(broken("side_px: 2", "side_px: 5").contains("block.side_px"));
        assert!(broken("hand_px: 14", "hand_px: 40").contains("tile_sweep"));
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
            ("gold on a block", ink.gold, &m.block),
            ("bone on the band of a heading", ink.bone, &m.head),
            ("dim on the plate at the top", ink.dim, &m.centre),
            ("rust on a block", ink.rust, &m.block),
            ("bone on the plate at the top", ink.bone, &m.centre),
            ("bone on a button", ink.bone, &m.button),
            (
                "bone on a button under the pointer",
                ink.bone,
                &m.button_hover,
            ),
            ("bone on a button that is on", ink.bone, &m.button_on),
            ("gold on a button that is on", ink.gold, &m.button_on),
            ("bone on the shown tab", ink.bone, &m.tab_on),
            ("dim on a tab", ink.dim, &m.tab),
            ("bone on a tab under the pointer", ink.bone, &m.tab_hover),
            ("bone on a group", ink.bone, &m.group_cell),
            (
                "bone on a group under the pointer",
                ink.bone,
                &m.group_hover,
            ),
            ("gold on the group in use", ink.gold, &m.group_on),
            ("gold on the word on a tile", ink.gold, &m.tile_place),
            ("bone on the tooltip", ink.bone, &m.tooltip),
            ("dim on the tooltip", ink.dim, &m.tooltip),
            ("rust on the tooltip", ink.rust, &m.tooltip),
            ("bone on a mission text", ink.bone, &m.text_plate),
            ("the text of an alert", ink.alert, &m.alert_plate),
            ("bone on a notice", ink.bone, &m.notice),
            ("bone on a tile's strip", ink.bone, &m.tile_strip),
            ("the ink of a price", ink.price, &m.tile_price),
            ("rust on the ground of a price", ink.rust, &m.tile_price),
            ("the credits", ink.credits, &m.display),
            ("the credits while short", ink.credits_short, &m.display),
            ("the gauge", ink.power, &m.display),
            ("the gauge while tight", ink.amber, &m.display),
            ("the gauge in low power", ink.power_short, &m.display),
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
