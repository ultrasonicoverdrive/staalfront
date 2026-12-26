//! Where the blocks of the in-game HUD stand (WP11.17i, rebuilt in WP11.17m-1, `docs/rules/hud.md`), in
//! `assets/config/hud.ron`: the two metric sets (full and compact), the fit minimum, the margins
//! and the coverage budget. Presentation only. The game turns these numbers into rectangles with
//! `sf_game::hud_layout`; what the blocks are made of is `hud_material.ron`.
//!
//! ```
//! use sf_data::hud_look::HudLook;
//!
//! let look = HudLook::embedded();
//! assert_eq!(look.full.deck.tile_px, (110, 81));
//! assert_eq!(look.compact.deck.tile_px, (83, 60));
//! ```

use serde::Deserialize;

/// The shipped file, compiled in, like the other tables.
pub const EMBEDDED_HUD_LOOK: &str = include_str!("../../../assets/config/hud.ron");

/// The smallest text of the HUD, logical pixels at scale 1: no size in the file is under it.
pub const SMALLEST_TEXT_PX: u16 = 12;

/// The map block: the map with the dots toggle over its corner, and the power gauge beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MinimapBlock {
    /// Space between the block's edge and the map and the gauge.
    pub pad_px: u16,
    /// Side of the square map.
    pub map_px: u16,
    /// The dots toggle.
    pub toggle_px: (u16, u16),
    /// Its distance from the map's top left corner, both ways.
    pub toggle_at_px: u16,
    /// Size of its label.
    pub toggle_sign_px: u16,
    /// Space between the map and the gauge, and the gauge's width.
    pub gauge_gap_px: u16,
    pub gauge_px: u16,
    /// The bolt on top of it, and the size of the figures at its foot.
    pub bolt_px: u16,
    pub text_px: u16,
    /// Its segments and their distance from its sides.
    pub segments: u16,
    pub side_px: u16,
}

impl MinimapBlock {
    /// Width of the block.
    pub fn width_px(&self) -> u32 {
        [
            self.pad_px,
            self.map_px,
            self.gauge_gap_px,
            self.gauge_px,
            self.pad_px,
        ]
        .into_iter()
        .map(u32::from)
        .sum()
    }
}

/// The control groups, mounted on top of the map block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Groups {
    /// How much of the mount shows, and its distance from the block's left side.
    pub size_px: (u16, u16),
    pub side_px: u16,
    /// Space between the mount's edge and the cells, and between two cells.
    pub pad_px: (u16, u16),
    pub gap_px: u16,
    pub text_px: u16,
    /// The sign of what is in a group; 0 = a mark of `mark_px` instead.
    pub sign_px: u16,
    pub mark_px: u16,
}

impl Groups {
    /// The control groups of the game: one cell each.
    pub const CELLS: u16 = 9;
}

/// The credits, mounted on top of the deck.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credits {
    /// How much of the mount shows, and its distance from the deck's right side.
    pub size_px: (u16, u16),
    pub side_px: u16,
    /// Space between the mount's edge and the display, and inside the display's sides.
    pub pad_px: (u16, u16),
    pub inset_px: u16,
    /// Height of a figure and how many places there are at least.
    pub figure_px: u16,
    pub places: u16,
    pub sign_px: u16,
}

/// The plate at the top: the time and the units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Centre {
    pub size_px: (u16, u16),
    pub text_px: u16,
    pub sign_px: u16,
    /// Space between a sign and its text, and on either side of the line between the two.
    pub gap_px: u16,
    pub sep_px: u16,
}

/// The selection slot; it is as high as every block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    /// The most it is wide beside the map block.
    pub width_px: u16,
    /// The most it is wide where it stands over the map block.
    pub over_map_px: u16,
}

/// The inside of the selection plate. The `_at_px` fields count from the plate's top.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Panel {
    /// Space between the plate's edge and its parts.
    pub pad_px: u16,
    /// More space beside the words and the cards of a group.
    pub side_px: u16,
    /// The picture of one thing at its largest.
    pub portrait_px: (u16, u16),
    /// The narrowest picture; where the words leave less, there is none.
    pub portrait_min_px: u16,
    /// Space between the picture and the words.
    pub portrait_gap_px: u16,
    /// The narrowest and the widest plate of one thing without a queue.
    pub unit_px: (u16, u16),
    pub name_at_px: u16,
    /// Size of the name (and of a group's header).
    pub name_px: u16,
    /// The name shrinks to this size before the picture gives way.
    pub name_min_px: u16,
    pub bar_at_px: u16,
    /// Height of the health bar.
    pub bar_px: u16,
    /// Hit points one segment of the bar stands for.
    pub segment_hp: u16,
    /// The most segments: a bar that would have more has segments of twice the points.
    pub segments_max: u16,
    pub row_at_px: u16,
    /// Height of a row of words.
    pub row_px: u16,
    /// Size of the words.
    pub text_px: u16,
    /// Space above and under the queue.
    pub queue_gap_px: u16,
    /// The front item of a queue and the others.
    pub front_px: (u16, u16),
    pub next_px: (u16, u16),
    pub next_gap_px: u16,
    /// The card of one kind of a group.
    pub card_px: (u16, u16),
    /// The narrowest card: where the buttons beside them leave less, the last card counts the rest.
    pub card_min_px: u16,
    pub card_at_px: u16,
    pub card_gap_px: u16,
    /// Height of the row of pips on a card, one for each unit.
    pub pip_px: u16,
    /// The most pips a card has; over it stands one bar for all of the kind.
    pub pips_max: u16,
    pub commands: Commands,
}

/// The command buttons of the selection plate (WP11.17m-5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Commands {
    /// A button at its largest: beside one unit's picture, beside a group's cards, under a factory's queue.
    pub unit_px: (u16, u16),
    pub group_px: (u16, u16),
    pub factory_px: (u16, u16),
    /// The narrowest a button gets; where there is less room the buttons go.
    pub min_width_px: u16,
    /// Space between two buttons, and between the buttons and what stands beside or over them.
    pub gap_px: u16,
    pub beside_px: u16,
    /// The sign, the space under it, the name and the key.
    pub sign_px: u16,
    pub sign_gap_px: u16,
    pub label_px: u16,
    pub key_px: u16,
    /// Distance of the sign, the name and the key from the button's edges.
    pub inset_px: u16,
}

impl Commands {
    /// The buttons of units stand in this many columns and rows.
    pub const COLUMNS: u16 = 3;
    pub const ROWS: u16 = 2;

    /// How high two rows of buttons `height` high are.
    fn rows_px(&self, height: u16) -> u32 {
        u32::from(Self::ROWS) * u32::from(height)
            + (u32::from(Self::ROWS) - 1) * u32::from(self.gap_px)
    }
}

/// The parts of the build deck. Its width is the sum of them, and so must the block's height be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Deck {
    /// Space between the deck's edge and its parts.
    pub pad_px: u16,
    /// One button of the rail (Repair, Sell, Loop): width and height.
    pub rail_plate_px: (u16, u16),
    /// Space between two rail buttons.
    pub rail_gap_px: u16,
    /// Space between the rail and the tabs and the grid.
    pub rail_to_grid_px: u16,
    /// Height of the tab row.
    pub tab_height_px: u16,
    /// Space between two tabs.
    pub tab_gap_px: u16,
    /// Space between the tab row and the grid.
    pub tab_row_gap_px: u16,
    /// One tile: width and height. The picture fills it.
    pub tile_px: (u16, u16),
    /// Space between two columns and between two rows.
    pub tile_gap_px: (u16, u16),
    /// Height of the strip along a tile's lower edge, which holds the name.
    pub strip_px: u16,
    /// Room right of the grid for the scroll mark.
    pub scroll_lane_px: u16,
    /// Height of a tile's progress bar, on top of the strip.
    pub bar_height_px: u16,
    /// Distance of a tile's texts from its sides.
    pub text_inset_px: u16,
    /// Text sizes.
    pub tab_px: u16,
    pub rail_px: u16,
    /// The signs on a tab and on a button of the rail, and the space between a sign and its word.
    pub tab_sign_px: u16,
    pub rail_sign_px: u16,
    pub sign_gap_px: u16,
    pub name_px: u16,
    pub price_px: u16,
    pub count_px: u16,
    pub percent_px: u16,
    pub why_px: u16,
}

/// A stack of text plates at the top: the most one is wide, the height of a row, the size of its text, the
/// space between two plates and beside a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cluster {
    pub width_px: u16,
    pub line_px: u16,
    pub text_px: u16,
    pub gap_px: u16,
    pub pad_px: u16,
}

/// One set of metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Metrics {
    /// Distance of a block from the frame.
    pub margin_px: u16,
    /// Height of every block.
    pub height_px: u16,
    pub minimap: MinimapBlock,
    pub groups: Groups,
    pub credits: Credits,
    pub centre: Centre,
    pub slot: Slot,
    pub panel: Panel,
    pub deck: Deck,
    pub mission: Cluster,
    pub notice: Cluster,
}

/// The words of the HUD's blocks.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Words {
    /// The tooltip of the toggle over the map: while the marks show, and while they do not.
    pub marks_hide: String,
    pub marks_show: String,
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
    /// A unit that is unseen where it stands (WP12.9-7), instead of the word of its order.
    pub hidden: String,
    /// What an alert says.
    pub alerts: AlertWords,
    /// What a harvester carries: "cargo 120 / 500" (`{held}`, `{capacity}`).
    pub cargo: String,
    /// What a factory is doing.
    pub factory: FactoryWords,
    /// What a structure of any kind is going through.
    pub structure: StructureWords,
    /// The command buttons.
    pub commands: CommandWords,
}

/// The words of one command button.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandWord {
    pub name: String,
    /// How the same is done without the button; `{key}` is the key the player has for it now.
    pub key: String,
    /// What the next click must be, for a command that waits for one; else empty.
    #[serde(default)]
    pub hint: String,
    /// Why the button is off; empty for one that never is.
    #[serde(default)]
    pub off: String,
}

/// The words of the command buttons.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandWords {
    pub attack: CommandWord,
    pub stop: CommandWord,
    pub hold: CommandWord,
    pub guard: CommandWord,
    pub scatter: CommandWord,
    pub fire: CommandWord,
    pub rally: CommandWord,
    pub add: CommandWord,
    pub next: CommandWord,
    pub cancel: CommandWord,
    /// In place of `{key}` for a command the player took the key from.
    pub no_key: String,
}

impl CommandWords {
    /// Each with its name in the file, whether it has a key of its own, waits for a click and can be off.
    fn all(&self) -> [(&'static str, &CommandWord, [bool; 3]); 10] {
        [
            ("attack", &self.attack, [true, true, true]),
            ("stop", &self.stop, [true, false, false]),
            ("hold", &self.hold, [true, false, false]),
            ("guard", &self.guard, [false, true, false]),
            ("scatter", &self.scatter, [true, false, false]),
            ("fire", &self.fire, [true, true, true]),
            ("rally", &self.rally, [true, true, true]),
            ("add", &self.add, [true, false, true]),
            ("next", &self.next, [true, false, true]),
            ("cancel", &self.cancel, [true, false, true]),
        ]
    }

    fn check(&self) -> Result<(), String> {
        if self.no_key.is_empty() {
            return Err("words.commands.no_key must not be empty".into());
        }
        for (field, word, [keyed, aimed, can_be_off]) in self.all() {
            if word.name.is_empty() || word.key.is_empty() {
                return Err(format!("words.commands.{field} must have a name and a key"));
            }
            if word.key.contains("{key}") != keyed {
                return Err(format!(
                    "words.commands.{field}.key: {{key}} where there is one"
                ));
            }
            if word.hint.is_empty() == aimed || word.off.is_empty() == can_be_off {
                return Err(format!(
                    "words.commands.{field}: a hint for one that waits for a click, a reason for one that can be off"
                ));
            }
        }
        Ok(())
    }
}

/// The alerts of the top left, in words.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlertWords {
    pub base_attacked: String,
    pub harvester_attacked: String,
    pub structure_lost: String,
    pub low_power: String,
    pub no_credits: String,
    pub storage_full: String,
}

impl AlertWords {
    fn all(&self) -> [&String; 6] {
        [
            &self.base_attacked,
            &self.harvester_attacked,
            &self.structure_lost,
            &self.low_power,
            &self.no_credits,
            &self.storage_full,
        ]
    }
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
    /// The window height at which the UI scale by itself is 1 ([`HudLook::scale_of_height`]).
    pub height_base_px: u16,
    /// The window (logical pixels) the HUD still lays out without overlap.
    pub fit_min_px: (u16, u16),
    /// A HUD frame lower than this (logical pixels) takes the compact metrics.
    pub compact_below_px: u16,
    /// Space between two blocks.
    pub gutter_px: u16,
    /// The ratio of the HUD frame on a wider window.
    pub frame_ratio: (u16, u16),
    /// The least open middle between the selection slot and the deck.
    pub open_middle_min_px: u16,
    /// The narrowest selection slot offered.
    pub slot_min_px: u16,
    /// The coverage budget at 1920 x 1080 and at 1536 x 864, in permille.
    pub coverage_permille: (u16, u16),
    /// From how much of the power that is made on the gauge is amber, permille; over 1000 it is red.
    pub power_tight_permille: u16,
    /// How long an alert stands, milliseconds.
    pub alert_ms: u16,
    /// The words of the blocks.
    pub words: Words,
    pub full: Metrics,
    pub compact: Metrics,
}

impl Deck {
    /// Columns of tiles in the grid.
    pub const COLUMNS: u16 = 5;
    /// Rows of tiles in the grid.
    pub const ROWS: u16 = 2;
    /// Tabs in the tab row.
    pub const TABS: u16 = 4;
    /// Buttons in the rail.
    pub const PLATES: u16 = 3;

    /// Width of the tile grid: five tiles and four gaps.
    pub fn grid_width_px(&self) -> u32 {
        u32::from(Self::COLUMNS) * u32::from(self.tile_px.0)
            + (u32::from(Self::COLUMNS) - 1) * u32::from(self.tile_gap_px.0)
    }

    /// Height of the tile grid: two rows and a gap.
    pub fn grid_height_px(&self) -> u32 {
        u32::from(Self::ROWS) * u32::from(self.tile_px.1)
            + (u32::from(Self::ROWS) - 1) * u32::from(self.tile_gap_px.1)
    }

    /// Width of the deck: the padding, the rail, the space after it, the grid and the scroll mark's room.
    pub fn width_px(&self) -> u32 {
        2 * u32::from(self.pad_px)
            + u32::from(self.rail_plate_px.0)
            + u32::from(self.rail_to_grid_px)
            + u32::from(self.scroll_lane_px)
            + self.grid_width_px()
    }

    /// Height of the deck: the padding, the tab row, the space under it and the grid.
    pub fn height_px(&self) -> u32 {
        2 * u32::from(self.pad_px)
            + u32::from(self.tab_height_px)
            + u32::from(self.tab_row_gap_px)
            + self.grid_height_px()
    }

    /// Height of the rail: three buttons and two gaps.
    pub fn rail_height_px(&self) -> u32 {
        u32::from(Self::PLATES) * u32::from(self.rail_plate_px.1)
            + (u32::from(Self::PLATES) - 1) * u32::from(self.rail_gap_px)
    }
}

impl Metrics {
    fn check(&self, which: &str) -> Result<(), String> {
        let (m, p, d) = (&self.minimap, &self.panel, &self.deck);
        let (g, c, t) = (&self.groups, &self.credits, &self.centre);
        for (name, v) in [
            ("minimap.map_px", m.map_px),
            ("minimap.toggle_px.0", m.toggle_px.0),
            ("minimap.toggle_px.1", m.toggle_px.1),
            ("slot.width_px", self.slot.width_px),
            ("slot.over_map_px", self.slot.over_map_px),
            ("panel.portrait_px.0", p.portrait_px.0),
            ("panel.portrait_px.1", p.portrait_px.1),
            ("panel.bar_px", p.bar_px),
            ("panel.segment_hp", p.segment_hp),
            ("panel.segments_max", p.segments_max),
            ("panel.row_px", p.row_px),
            ("panel.front_px.0", p.front_px.0),
            ("panel.front_px.1", p.front_px.1),
            ("panel.next_px.0", p.next_px.0),
            ("panel.next_px.1", p.next_px.1),
            ("panel.card_px.0", p.card_px.0),
            ("panel.card_px.1", p.card_px.1),
            ("panel.card_min_px", p.card_min_px),
            ("panel.pip_px", p.pip_px),
            ("panel.pips_max", p.pips_max),
            ("panel.commands.min_width_px", p.commands.min_width_px),
            ("panel.commands.sign_px", p.commands.sign_px),
            ("deck.tab_sign_px", d.tab_sign_px),
            ("deck.rail_sign_px", d.rail_sign_px),
            ("deck.rail_plate_px.0", d.rail_plate_px.0),
            ("deck.rail_plate_px.1", d.rail_plate_px.1),
            ("deck.tab_height_px", d.tab_height_px),
            ("deck.tile_px.0", d.tile_px.0),
            ("deck.tile_px.1", d.tile_px.1),
            ("deck.strip_px", d.strip_px),
            ("deck.bar_height_px", d.bar_height_px),
            ("minimap.gauge_px", m.gauge_px),
            ("minimap.segments", m.segments),
            ("groups.size_px.1", g.size_px.1),
            ("groups.mark_px", g.mark_px),
            ("credits.size_px.1", c.size_px.1),
            ("credits.places", c.places),
            ("centre.size_px.0", t.size_px.0),
            ("centre.size_px.1", t.size_px.1),
            ("mission.width_px", self.mission.width_px),
            ("mission.line_px", self.mission.line_px),
            ("notice.width_px", self.notice.width_px),
            ("notice.line_px", self.notice.line_px),
        ] {
            if v == 0 {
                return Err(format!("{which}.{name} must be above 0"));
            }
        }
        for (name, v) in [
            ("minimap.toggle_sign_px", m.toggle_sign_px),
            ("panel.name_px", p.name_px),
            ("panel.name_min_px", p.name_min_px),
            ("panel.text_px", p.text_px),
            ("panel.commands.label_px", p.commands.label_px),
            ("panel.commands.key_px", p.commands.key_px),
            ("deck.tab_px", d.tab_px),
            ("deck.rail_px", d.rail_px),
            ("deck.name_px", d.name_px),
            ("deck.price_px", d.price_px),
            ("deck.count_px", d.count_px),
            ("deck.percent_px", d.percent_px),
            ("deck.why_px", d.why_px),
            ("minimap.text_px", m.text_px),
            ("groups.text_px", g.text_px),
            ("credits.figure_px", c.figure_px),
            ("centre.text_px", t.text_px),
            ("mission.text_px", self.mission.text_px),
            ("notice.text_px", self.notice.text_px),
        ] {
            if v < SMALLEST_TEXT_PX {
                return Err(format!(
                    "{which}.{name}: no text is under {SMALLEST_TEXT_PX} px"
                ));
            }
        }
        let height = u32::from(self.height_px);
        if m.map_px + 2 * m.pad_px > self.height_px {
            return Err(format!("{which}.minimap.map_px is larger than the block"));
        }
        if m.toggle_px.0.max(m.toggle_px.1) + 2 * m.toggle_at_px > m.map_px {
            return Err(format!("{which}.minimap.toggle_px does not fit the map"));
        }
        if p.name_min_px > p.name_px {
            return Err(format!("{which}.panel.name_min_px is above name_px"));
        }
        // One baseline and one height: the deck's parts fill the block exactly.
        if d.height_px() != height {
            return Err(format!(
                "{which}.deck: its parts are {} px high, the block is {height}",
                d.height_px()
            ));
        }
        if d.rail_height_px() > height - 2 * u32::from(d.pad_px) {
            return Err(format!("{which}.deck: the rail is taller than the deck"));
        }
        // Under the price: a row for how far along it is, the bar and the strip with the name.
        if d.name_px > d.strip_px
            || d.price_px + d.percent_px + d.bar_height_px + d.strip_px > d.tile_px.1
        {
            return Err(format!(
                "{which}.deck: the tile has no room for its price, its percent and its name"
            ));
        }
        // The cells of the groups and the figures of the credits fit their mounts.
        let gaps = 2 * g.pad_px.0 + (Groups::CELLS - 1) * g.gap_px;
        if gaps + Groups::CELLS * g.text_px > g.size_px.0 || u32::from(g.size_px.0) > m.width_px() {
            return Err(format!("{which}.groups: nine cells do not fit the mount"));
        }
        let inside = 2 * (c.pad_px.0 + c.inset_px) + c.sign_px + c.places * c.figure_px;
        if inside > c.size_px.0 || c.pad_px.1 + c.figure_px > c.size_px.1 {
            return Err(format!("{which}.credits: the figures do not fit the mount"));
        }
        if d.grid_width_px() < u32::from(Deck::TABS) * 24 {
            return Err(format!("{which}.deck: the tabs are narrower than 24 px"));
        }
        let inside = height - 2 * u32::from(p.pad_px).min(height / 2);
        if u32::from(p.portrait_px.1) > inside || p.portrait_min_px > p.portrait_px.0 {
            return Err(format!("{which}.panel.portrait_px does not fit the block"));
        }
        if p.unit_px.0 > p.unit_px.1 || p.unit_px.1 > self.slot.width_px {
            return Err(format!(
                "{which}.panel.unit_px: the narrowest, then the widest, within the slot"
            ));
        }
        if u32::from(p.card_at_px) + u32::from(p.card_px.1) > height {
            return Err(format!("{which}.panel.card_px does not fit the block"));
        }
        // A factory's plate: the name, the bar, a row of words, the queue and a row under it.
        let factory = [p.row_at_px, p.row_px, p.queue_gap_px, p.front_px.1];
        let factory: u32 = factory.into_iter().map(u32::from).sum();
        let rest = [p.queue_gap_px, p.row_px, p.pad_px];
        if factory + rest.into_iter().map(u32::from).sum::<u32>() > height {
            return Err(format!("{which}.panel: a queue and its rows do not fit"));
        }
        // The buttons: under a factory's queue in the place of the row there, under one unit's two rows of
        // words, and as high as the cards of a group at most.
        let c = &p.commands;
        let under_queue = factory + u32::from(p.queue_gap_px + c.factory_px.1 + p.pad_px);
        let words = u32::from(p.row_at_px) + 2 * u32::from(p.row_px) + u32::from(p.pad_px);
        if under_queue > height
            || words + c.rows_px(c.unit_px.1) > height
            || c.rows_px(c.group_px.1) > u32::from(p.card_px.1)
        {
            return Err(format!(
                "{which}.panel.commands: the buttons do not fit the block"
            ));
        }
        let narrow = c.unit_px.0.min(c.group_px.0).min(c.factory_px.0);
        if c.min_width_px > narrow || p.card_min_px > p.card_px.0 {
            return Err(format!(
                "{which}.panel: a narrowest is wider than the widest"
            ));
        }
        // A pip and the line after it are at least 5 px on the narrowest card.
        if p.pips_max * 5 > p.card_min_px {
            return Err(format!(
                "{which}.panel.pips_max: more pips than the narrowest card shows"
            ));
        }
        if c.sign_px + 2 * c.inset_px > c.min_width_px {
            return Err(format!(
                "{which}.panel.commands.sign_px is wider than a button"
            ));
        }
        if d.rail_sign_px + d.sign_gap_px + d.rail_px > d.rail_plate_px.1
            || d.tab_sign_px > d.tab_height_px
        {
            return Err(format!("{which}.deck: a sign does not fit its button"));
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
        if !(1..=1000).contains(&look.power_tight_permille) {
            return Err("power_tight_permille must be 1 to 1000".into());
        }
        if look.alert_ms == 0 {
            return Err("alert_ms must be above 0".into());
        }
        if look.height_base_px == 0 {
            return Err("height_base_px must be above 0".into());
        }
        if look.words.marks_hide.is_empty()
            || look.words.marks_show.is_empty()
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
            || look.words.hidden.is_empty()
            || look.words.cargo.is_empty()
            || look.words.alerts.all().iter().any(|w| w.is_empty())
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
        w.commands.check()?;
        look.full.check("full")?;
        look.compact.check("compact")?;
        Ok(look)
    }

    /// The shipped look. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> HudLook {
        HudLook::parse(EMBEDDED_HUD_LOOK).unwrap_or_else(|e| panic!("assets/config/hud.ron: {e}"))
    }

    /// The factor the UI has by itself in a window `height` physical pixels high whose scale factor is
    /// `dpi`: the height over `height_base_px`, never under 1; a larger scale factor stands (the two are
    /// never multiplied: a large scale factor belongs to a high window). The player's setting comes on top.
    pub fn scale_of_height(&self, height: u32, dpi: f64) -> f64 {
        let of_height = f64::from(height) / f64::from(self.height_base_px);
        if of_height > 1.0 {
            of_height.max(dpi)
        } else {
            dpi
        }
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
