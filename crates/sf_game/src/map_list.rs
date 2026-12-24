//! The maps the setup screen of "Match against the computer" lists (WP15.1b-2, docs/rules/menus.md "The map
//! choice").
//!
//! The list is **data**: one small file for each listed map in `assets/skirmish/` ([`MapListing`]) that names the
//! match file to play (a bare name under `assets/matches`, as `--match` takes it), the name the player reads and a
//! sort number. A match file that has no listing there is never shown, whatever it is called: the test, duel,
//! demo and bench matches are simply not listed. A new map appears by adding its listing file.
//!
//! [`read_list`] reads the folder once, when the screen opens (never per frame), and checks every listed match the
//! way the game would start it: the file reads, its map loads, the local player takes part and a computer plays
//! the other seat, and the props file it names reads. What it finds out (size, number of players, the start places
//! and the ground for the picture, which the radar's painter paints) goes into a [`MapRow`]; a listing that cannot be
//! used becomes a row that cannot be started, with the reason, and a line on stderr. Nothing here reaches the simulation.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;
use sf_data::map::Map;
use sf_data::mission::{Controller, MissionDef};
use sf_data::units::UnitDefs;

use crate::matchplay;

/// The folder of the listing files under `assets`. An engine constant: the place a listing is looked for, like
/// `matches` and `maps`.
pub const DIR: &str = "skirmish";

/// One listing file: what makes a match file a map of the setup screen.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MapListing {
    /// The match to play, as `--match` names it: a bare name under `assets/matches` (`m1_ai`).
    pub match_file: String,
    /// What the player reads.
    pub name: String,
    /// The list is sorted by this, then by the listing's file name.
    pub order: i32,
}

impl MapListing {
    /// Parses and checks a listing.
    pub fn from_ron(text: &str) -> Result<MapListing, String> {
        let l: MapListing = ron::from_str(text).map_err(|e| e.to_string())?;
        let plain = !l.match_file.is_empty()
            && l.match_file
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if !plain {
            return Err(format!(
                "match_file \"{}\" must be a bare match name under assets/matches",
                l.match_file
            ));
        }
        if l.name.trim().is_empty() {
            return Err("name is empty".into());
        }
        Ok(l)
    }
}

/// What the picture of a map is painted from: its ground, as the radar has it (no fog, no ore amounts; not painted
/// here, `sf_ui::Ui::map_picture` does that at the size it is shown at), and the start places.
#[derive(Clone, Debug)]
pub struct MapPreview {
    pub ground: sf_ui::Minimap,
    /// `(player, cell x, cell y)` of the first object of each player of the match.
    pub starts: Vec<(u8, u32, u32)>,
}

impl PartialEq for MapPreview {
    fn eq(&self, other: &Self) -> bool {
        self.starts == other.starts && self.ground.same_ground(&other.ground)
    }
}

impl Eq for MapPreview {}

impl MapPreview {
    pub fn new(map: &Map, starts: Vec<(u8, u32, u32)>) -> MapPreview {
        MapPreview {
            ground: sf_ui::Minimap::new(map, crate::radar_look::shipped()),
            starts,
        }
    }
}

/// What a usable map says of itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapInfo {
    /// The map's size in cells.
    pub cells: (u32, u32),
    /// The seats of the match.
    pub players: usize,
    pub preview: Arc<MapPreview>,
}

/// Whether a row can be started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MapState {
    Ready(MapInfo),
    /// Cannot be played: the reason the player reads.
    Broken(String),
}

/// One row of the setup screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapRow {
    /// The listing file's name without `.ron`: what the settings file remembers.
    pub id: String,
    pub name: String,
    /// The match file to start (`--match <this>`).
    pub match_file: String,
    pub state: MapState,
}

impl MapRow {
    pub fn is_ready(&self) -> bool {
        matches!(self.state, MapState::Ready(_))
    }

    pub fn info(&self) -> Option<&MapInfo> {
        match &self.state {
            MapState::Ready(info) => Some(info),
            MapState::Broken(_) => None,
        }
    }
}

/// Reads the listing folder under `assets` and every match it lists. A missing folder is an empty list.
pub fn read_list(assets: &Path) -> Vec<MapRow> {
    let Ok(entries) = std::fs::read_dir(assets.join(DIR)) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "ron"))
        .collect();
    // The folder's own order is the operating system's: sorted by name, so the list is the same everywhere.
    files.sort();
    let defs = UnitDefs::embedded();
    let mut rows: Vec<(i32, MapRow)> = Vec::new();
    for file in files {
        let id = file
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        let row = match std::fs::read_to_string(&file)
            .map_err(|e| format!("cannot read: {e}"))
            .and_then(|t| MapListing::from_ron(&t))
        {
            Ok(listing) => {
                let state = match inspect(&listing, assets, &defs) {
                    Ok(info) => MapState::Ready(info),
                    Err(why) => {
                        eprintln!("sf_game: map {id} is listed but cannot be played: {why}");
                        MapState::Broken(why)
                    }
                };
                (
                    listing.order,
                    MapRow {
                        id,
                        name: listing.name,
                        match_file: listing.match_file,
                        state,
                    },
                )
            }
            Err(why) => {
                eprintln!("sf_game: listing {} is not usable: {why}", file.display());
                (
                    i32::MAX,
                    MapRow {
                        name: id.clone(),
                        match_file: String::new(),
                        id,
                        state: MapState::Broken(why),
                    },
                )
            }
        };
        rows.push(row);
    }
    // Stable: equal numbers stay in the listing files' name order.
    rows.sort_by_key(|(order, _)| *order);
    rows.into_iter().map(|(_, row)| row).collect()
}

/// Checks the match of `listing` the way the game starts it and gathers what the row shows.
fn inspect(listing: &MapListing, assets: &Path, defs: &UnitDefs) -> Result<MapInfo, String> {
    let path = matchplay::file_path(Some(Path::new(&listing.match_file)), assets);
    let def = matchplay::load(&path).map_err(|e| format!("match file: {e}"))?;
    let dir = matchplay::map_dir(&def, assets);
    let map = Map::load(&dir).map_err(|e| format!("map {}: {e}", def.map))?;
    let cells = map.size_in_cells();
    matchplay::check(&def, defs, cells, crate::commands::LOCAL_PLAYER)?;
    if !def
        .players
        .iter()
        .any(|p| matches!(p.controller, Controller::Ai { .. }))
    {
        return Err("no seat is played by the computer".into());
    }
    matchplay::prop_rules(&def, defs, assets, cells)?;
    Ok(MapInfo {
        cells,
        players: def.players.len(),
        preview: Arc::new(MapPreview::new(&map, start_cells(&def))),
    })
}

/// The first object of each player: where its base stands. `(player, cell x, cell y)`.
pub fn start_cells(def: &MissionDef) -> Vec<(u8, u32, u32)> {
    def.players
        .iter()
        .filter_map(|p| p.objects.first().map(|o| (p.id, o.cell.0, o.cell.1)))
        .collect()
}

/// A row for the tests of the menu and its layout: a map of `cells` with `players` seats, no file read. The picture
/// is a generated map of 24 x 16 cells, another one for each `id`, with player 0 in the south-west and player 1 in
/// the north-east.
#[cfg(test)]
pub(crate) fn fake_row(id: &str, name: &str, cells: (u32, u32), players: usize) -> MapRow {
    MapRow {
        id: id.to_owned(),
        name: name.to_owned(),
        match_file: format!("{id}_ai"),
        state: MapState::Ready(MapInfo {
            cells,
            players,
            preview: Arc::new(MapPreview::new(
                &sf_data::map::generate::generate_cells(24, 16, id.bytes().map(u32::from).sum()),
                vec![(0, 2, 13), (1, 21, 2)],
            )),
        }),
    }
}

/// A row that cannot be played, for the same tests.
#[cfg(test)]
pub(crate) fn broken_row(id: &str, name: &str, why: &str) -> MapRow {
    MapRow {
        id: id.to_owned(),
        name: name.to_owned(),
        match_file: format!("{id}_ai"),
        state: MapState::Broken(why.to_owned()),
    }
}

#[cfg(test)]
mod tests;
