//! Where the blocks of the in-game HUD stand (WP11.17i, `docs/rules/hud.md`), in
//! `assets/config/hud.ron`: the two metric sets (full and compact), the fit minimum, the margins
//! and the coverage budget. Presentation only. The game turns these numbers into rectangles with
//! `sf_game::hud_layout`.
//!
//! ```
//! use sf_data::hud_look::HudLook;
//!
//! let look = HudLook::embedded();
//! assert_eq!(look.full.deck.tile_px, (60, 66));
//! assert_eq!(look.compact.deck.tile_px, (52, 58));
//! ```

use serde::Deserialize;

/// The shipped file, compiled in, like the other tables.
pub const EMBEDDED_HUD_LOOK: &str = include_str!("../../../assets/config/hud.ron");

/// The minimap block: a strip with the dots toggle on top, the map under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MinimapBlock {
    /// Width of the block; the height is the strip and the map.
    pub width_px: u16,
    /// Height of the strip on top.
    pub strip_px: u16,
    /// Side of the square map, centred in the block's width.
    pub map_px: u16,
    /// The dots toggle in the strip, at its right.
    pub toggle_px: (u16, u16),
}

/// A width and a height.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub width_px: u16,
    pub height_px: u16,
}

/// The parts of the build deck. Its own size is the sum of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Deck {
    /// Space between the deck's edge and its parts.
    pub pad_px: u16,
    /// One plate of the rail (Repair, Sell, Loop): width and height.
    pub rail_plate_px: (u16, u16),
    /// Space between two rail plates.
    pub rail_gap_px: u16,
    /// Space between the rail and the tabs and the grid.
    pub rail_to_grid_px: u16,
    /// Height of the tab row.
    pub tab_height_px: u16,
    /// Space between two tabs.
    pub tab_gap_px: u16,
    /// Space between the tab row and the grid.
    pub tab_row_gap_px: u16,
    /// One tile: width and height.
    pub tile_px: (u16, u16),
    /// Space between two tiles.
    pub tile_gap_px: u16,
    /// Height of a tile's picture well (its width is the tile's).
    pub well_height_px: u16,
    /// Height of a tile's progress bar, in the lowest rows of its strip.
    pub bar_height_px: u16,
    /// Space under the grid besides `pad_px`: the stitched line of the deck's frame lies 6 px inside
    /// its edge, and the bars of the lowest tiles must not touch it.
    pub bottom_extra_px: u16,
}

/// The resources plate: the credits left, the power bar right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resources {
    pub width_px: u16,
    pub height_px: u16,
    /// Space between the plate's edge and its parts, and between the two parts.
    pub pad_px: u16,
    /// Width of the power bar.
    pub power_width_px: u16,
}

/// The mission cluster: its width and the height of one line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cluster {
    pub width_px: u16,
    pub line_px: u16,
}

/// One set of metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Metrics {
    pub minimap: MinimapBlock,
    pub slot: Slot,
    pub deck: Deck,
    pub resources: Resources,
    pub mission: Cluster,
    pub notice: Cluster,
}

/// The words of the HUD's blocks.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Words {
    /// The title in the minimap's strip.
    pub map: String,
    /// The label of the dots toggle in the minimap's strip.
    pub dots: String,
    /// The header of the selection slot after the count: "3 selected".
    pub selected: String,
    /// The header of the selection slot while an enemy unit is inspected.
    pub inspecting: String,
    /// The tag of a readout that is the first of several selected: "first of 3 selected" (`{n}`).
    pub first_of: String,
    /// The tag of an enemy's thing that is inspected.
    pub enemy: String,
    /// The tag of a thing of nobody's (a civilian, a neutral object) that is inspected.
    pub neutral: String,
    /// What a unit is doing, in one word each (the selection panel).
    pub idle: String,
    pub moving: String,
    pub attacking: String,
    pub holding: String,
    pub guarding: String,
    /// What a harvester carries: "cargo 120 / 500" (`{held}`, `{capacity}`).
    pub cargo: String,
    /// What a factory is doing.
    pub factory: FactoryWords,
    /// What a structure of any kind is going through.
    pub structure: StructureWords,
}

/// What a structure is going through, in words; one that stands and has nothing to say has no word.
/// `{percent}` is how far the construction is.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StructureWords {
    pub constructing: String,
    /// The same, waiting for credits.
    pub constructing_waits: String,
    pub repairing: String,
    pub repair_waits: String,
    pub selling: String,
    /// Its owner uses more power than it makes.
    pub low_power: String,
}

impl StructureWords {
    fn all(&self) -> [&String; 6] {
        [
            &self.constructing,
            &self.constructing_waits,
            &self.repairing,
            &self.repair_waits,
            &self.selling,
            &self.low_power,
        ]
    }
}

/// What a factory is doing, in words; the `_short` ones for a full slot, the reason first. `{name}` is
/// the structure that is missing.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactoryWords {
    pub idle: String,
    pub building: String,
    pub waiting_credits: String,
    pub waiting_credits_short: String,
    pub waiting_exit: String,
    pub waiting_exit_short: String,
    pub needs: String,
    pub needs_short: String,
    pub stopped: String,
    pub not_standing: String,
    /// The factory has a rally point (the flag on the map shows where).
    pub rally_set: String,
}

impl FactoryWords {
    fn all(&self) -> [&String; 11] {
        [
            &self.idle,
            &self.building,
            &self.waiting_credits,
            &self.waiting_credits_short,
            &self.waiting_exit,
            &self.waiting_exit_short,
            &self.needs,
            &self.needs_short,
            &self.stopped,
            &self.not_standing,
            &self.rally_set,
        ]
    }
}

/// The look of the HUD's layout.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HudLook {
    /// The window (logical pixels) the HUD still lays out without overlap.
    pub fit_min_px: (u16, u16),
    /// A HUD frame lower than this (logical pixels) takes the compact metrics.
    pub compact_below_px: u16,
    /// Distance of a block from the frame.
    pub margin_px: u16,
    /// Space between the minimap block and the selection slot.
    pub gutter_px: u16,
    /// The ratio of the HUD frame on a wider window.
    pub frame_ratio: (u16, u16),
    /// The least open middle between the selection slot and the deck.
    pub open_middle_min_px: u16,
    /// The narrowest selection slot offered.
    pub slot_min_px: u16,
    /// The coverage budget at 1920 x 1080 and at 1536 x 864, in permille.
    pub coverage_permille: (u16, u16),
    /// Height of the accent edge on top of the deck and the minimap block.
    pub accent_edge_px: u16,
    /// Size of the title in the minimap's strip.
    pub title_px: u16,
    /// For how many frames a tile's well keeps its size before the pictures are made for it.
    pub picture_settle_frames: u16,
    /// The words of the blocks.
    pub words: Words,
    pub full: Metrics,
    pub compact: Metrics,
}

impl Deck {
    /// Columns of tiles in the grid.
    pub const COLUMNS: u16 = 8;
    /// Rows of tiles in the grid.
    pub const ROWS: u16 = 2;
    /// Tabs in the tab row.
    pub const TABS: u16 = 4;
    /// Plates in the rail.
    pub const PLATES: u16 = 3;

    /// Width of the tile grid: eight tiles and seven gaps.
    pub fn grid_width_px(&self) -> u32 {
        u32::from(Self::COLUMNS) * u32::from(self.tile_px.0)
            + (u32::from(Self::COLUMNS) - 1) * u32::from(self.tile_gap_px)
    }

    /// Height of the tile grid: two rows and a gap.
    pub fn grid_height_px(&self) -> u32 {
        u32::from(Self::ROWS) * u32::from(self.tile_px.1)
            + (u32::from(Self::ROWS) - 1) * u32::from(self.tile_gap_px)
    }

    /// Width of the deck: the padding, the rail, the space after it and the grid.
    pub fn width_px(&self) -> u32 {
        2 * u32::from(self.pad_px)
            + u32::from(self.rail_plate_px.0)
            + u32::from(self.rail_to_grid_px)
            + self.grid_width_px()
    }

    /// Height of the deck: the padding, the tab row, the space under it and the grid.
    pub fn height_px(&self) -> u32 {
        2 * u32::from(self.pad_px)
            + u32::from(self.tab_height_px)
            + u32::from(self.tab_row_gap_px)
            + self.grid_height_px()
            + u32::from(self.bottom_extra_px)
    }

    /// Height of the rail: three plates and two gaps.
    pub fn rail_height_px(&self) -> u32 {
        u32::from(Self::PLATES) * u32::from(self.rail_plate_px.1)
            + (u32::from(Self::PLATES) - 1) * u32::from(self.rail_gap_px)
    }
}

impl MinimapBlock {
    /// Height of the block: the strip and the map.
    pub fn height_px(&self) -> u32 {
        u32::from(self.strip_px) + u32::from(self.map_px)
    }
}

impl Metrics {
    fn check(&self, which: &str) -> Result<(), String> {
        let (m, d, r) = (&self.minimap, &self.deck, &self.resources);
        let zero = |name: &str, v: u16| {
            if v == 0 {
                Err(format!("{which}.{name} must be above 0"))
            } else {
                Ok(())
            }
        };
        zero("minimap.width_px", m.width_px)?;
        zero("minimap.strip_px", m.strip_px)?;
        zero("minimap.map_px", m.map_px)?;
        zero("minimap.toggle_px.0", m.toggle_px.0)?;
        zero("minimap.toggle_px.1", m.toggle_px.1)?;
        zero("slot.width_px", self.slot.width_px)?;
        zero("slot.height_px", self.slot.height_px)?;
        zero("deck.rail_plate_px.0", d.rail_plate_px.0)?;
        zero("deck.rail_plate_px.1", d.rail_plate_px.1)?;
        zero("deck.tab_height_px", d.tab_height_px)?;
        zero("deck.tile_px.0", d.tile_px.0)?;
        zero("deck.tile_px.1", d.tile_px.1)?;
        zero("deck.well_height_px", d.well_height_px)?;
        zero("deck.bar_height_px", d.bar_height_px)?;
        zero("resources.width_px", r.width_px)?;
        zero("resources.height_px", r.height_px)?;
        zero("resources.power_width_px", r.power_width_px)?;
        zero("mission.width_px", self.mission.width_px)?;
        zero("mission.line_px", self.mission.line_px)?;
        zero("notice.width_px", self.notice.width_px)?;
        zero("notice.line_px", self.notice.line_px)?;
        if m.map_px > m.width_px {
            return Err(format!("{which}.minimap.map_px is wider than the block"));
        }
        if m.toggle_px.0 + 4 > m.width_px || m.toggle_px.1 > m.strip_px {
            return Err(format!("{which}.minimap.toggle_px does not fit the strip"));
        }
        // The strip of a tile (what is under the well) must hold the bar and a line of text.
        if d.well_height_px + d.bar_height_px + 12 > d.tile_px.1 {
            return Err(format!(
                "{which}.deck: the tile has no room for a bar and a line of text under its well"
            ));
        }
        // The rail is not taller than the inside of the deck.
        if d.rail_height_px() > d.height_px() - 2 * u32::from(d.pad_px) {
            return Err(format!("{which}.deck: the rail is taller than the deck"));
        }
        // The tab row is as wide as the grid, so every tab has a whole width.
        let tabs_gap = (u32::from(Deck::TABS) - 1) * u32::from(d.tab_gap_px);
        if d.grid_width_px() <= tabs_gap + u32::from(Deck::TABS) * 24 {
            return Err(format!("{which}.deck: the tabs are narrower than 24 px"));
        }
        if r.power_width_px + 3 * r.pad_px > r.width_px {
            return Err(format!(
                "{which}.resources: the power bar leaves no room for the credits"
            ));
        }
        Ok(())
    }
}

impl HudLook {
    /// Reads and checks the look. The error says what is wrong.
    pub fn parse(text: &str) -> Result<HudLook, String> {
        let look: HudLook = ron::from_str(text).map_err(|e| e.to_string())?;
        if look.fit_min_px.0 == 0 || look.fit_min_px.1 == 0 {
            return Err("fit_min_px must be above 0".into());
        }
        if look.frame_ratio.0 == 0 || look.frame_ratio.1 == 0 {
            return Err("frame_ratio must be above 0".into());
        }
        if look.compact_below_px == 0 {
            return Err("compact_below_px must be above 0".into());
        }
        if look.coverage_permille.0 > 1000 || look.coverage_permille.1 > 1000 {
            return Err("coverage_permille is at most 1000".into());
        }
        if look.accent_edge_px == 0 || look.accent_edge_px > 4 {
            return Err("accent_edge_px must be 1 to 4".into());
        }
        if look.title_px == 0 {
            return Err("title_px must be above 0".into());
        }
        if look.words.map.is_empty()
            || look.words.dots.is_empty()
            || look.words.selected.is_empty()
            || look.words.inspecting.is_empty()
            || look.words.first_of.is_empty()
            || look.words.enemy.is_empty()
            || look.words.neutral.is_empty()
            || look.words.idle.is_empty()
            || look.words.moving.is_empty()
            || look.words.attacking.is_empty()
            || look.words.holding.is_empty()
            || look.words.guarding.is_empty()
            || look.words.cargo.is_empty()
            || look.words.factory.all().iter().any(|w| w.is_empty())
            || look.words.structure.all().iter().any(|w| w.is_empty())
        {
            return Err("words must not be empty".into());
        }
        // A word that is filled in must have the place for it, else the number or the name is lost.
        let (w, f, s) = (&look.words, &look.words.factory, &look.words.structure);
        for (field, word, place) in [
            ("first_of", &w.first_of, "{n}"),
            ("cargo", &w.cargo, "{held}"),
            ("cargo", &w.cargo, "{capacity}"),
            ("factory.needs", &f.needs, "{name}"),
            ("factory.needs_short", &f.needs_short, "{name}"),
            ("structure.constructing", &s.constructing, "{percent}"),
            (
                "structure.constructing_waits",
                &s.constructing_waits,
                "{percent}",
            ),
        ] {
            if !word.contains(place) {
                return Err(format!("words.{field} must hold {place}"));
            }
        }
        look.full.check("full")?;
        look.compact.check("compact")?;
        Ok(look)
    }

    /// The shipped look. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> HudLook {
        HudLook::parse(EMBEDDED_HUD_LOOK).unwrap_or_else(|e| panic!("assets/config/hud.ron: {e}"))
    }

    /// The metrics for a HUD frame `height_logical` logical pixels high.
    pub fn metrics(&self, height_logical: f32) -> &Metrics {
        if height_logical < f32::from(self.compact_below_px) {
            &self.compact
        } else {
            &self.full
        }
    }
}

#[cfg(test)]
mod tests;
