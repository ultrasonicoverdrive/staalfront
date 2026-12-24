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
//! the other seat. What it finds out (size, number of players, the start places and a small picture painted by the
//! radar's own painter) goes into a [`MapRow`]; a listing that cannot be used becomes a row that cannot be
//! started, with the reason, and a line on stderr. Nothing here reaches the simulation.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;
use sf_data::map::Map;
use sf_data::mission::{Controller, MissionDef};
use sf_data::units::UnitDefs;

use crate::matchplay;
use crate::menu_look::MapPreviewLook;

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

/// The small picture of a map: `w` by `h` squares of ground colour, and the start places in the same squares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapPreview {
    pub w: u32,
    pub h: u32,
    /// Row-major, top row first (north).
    pub rgb: Vec<[u8; 3]>,
    /// `(player, square x, square y)` of the first object of each player of the match.
    pub starts: Vec<(u8, u32, u32)>,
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
pub fn read_list(assets: &Path, look: &MapPreviewLook) -> Vec<MapRow> {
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
                let state = match inspect(&listing, assets, &defs, look) {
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
fn inspect(
    listing: &MapListing,
    assets: &Path,
    defs: &UnitDefs,
    look: &MapPreviewLook,
) -> Result<MapInfo, String> {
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
    let starts = start_cells(&def);
    Ok(MapInfo {
        cells,
        players: def.players.len(),
        preview: Arc::new(paint(&map, &starts, look.grid)),
    })
}

/// The first object of each player: where its base stands. `(player, cell x, cell y)`.
pub fn start_cells(def: &MissionDef) -> Vec<(u8, u32, u32)> {
    def.players
        .iter()
        .filter_map(|p| p.objects.first().map(|o| (p.id, o.cell.0, o.cell.1)))
        .collect()
}

/// How many pixels of the radar's picture go into one square of the preview, each way. An engine constant: the
/// box average over them smooths the radar's ground texture, which is drawn for a full-size map.
const OVERSAMPLE: u32 = 4;

/// The preview of `map`: the radar's own picture (`sf_ui::Minimap`, the same terrain kinds and colours as the HUD's
/// map, no fog and no ore amounts) cut down to at most `grid` squares on the longer side.
pub fn paint(map: &Map, starts: &[(u8, u32, u32)], grid: u16) -> MapPreview {
    let (cw, ch) = map.size_in_cells();
    let (cw, ch) = (cw.max(1), ch.max(1));
    let longer = cw.max(ch);
    let look = crate::radar_look::shipped();
    let mut minimap = sf_ui::Minimap::new(map, look);
    let side = f32::from(grid) * OVERSAMPLE as f32;
    let shown = (
        side * cw as f32 / longer as f32,
        side * ch as f32 / longer as f32,
    );
    minimap.fit(look, shown, 1.0);
    let image = minimap.image();
    let (gw, gh) = squares(cw, ch, u32::from(grid));
    let rgb = cut_down(&image.rgba, image.width, image.height, gw, gh);
    let starts = starts
        .iter()
        .map(|&(p, x, y)| (p, (x * gw / cw).min(gw - 1), (y * gh / ch).min(gh - 1)))
        .collect();
    MapPreview {
        w: gw,
        h: gh,
        rgb,
        starts,
    }
}

/// The squares of a preview of a `cw` by `ch` map with `grid` on the longer side: at least 1 each way.
pub fn squares(cw: u32, ch: u32, grid: u32) -> (u32, u32) {
    let longer = cw.max(ch).max(1);
    let one = |c: u32| {
        (c * grid + longer / 2)
            .checked_div(longer)
            .unwrap_or(1)
            .max(1)
    };
    (one(cw), one(ch))
}

/// Cuts an RGBA picture of `iw` by `ih` pixels down to `gw` by `gh` squares by the average of the pixels under each
/// square (integer arithmetic, alpha ignored). A picture with no pixels gives black squares.
pub fn cut_down(rgba: &[u8], iw: u32, ih: u32, gw: u32, gh: u32) -> Vec<[u8; 3]> {
    let mut out = Vec::with_capacity((gw * gh) as usize);
    for gy in 0..gh {
        let (y0, y1) = span(gy, gh, ih);
        for gx in 0..gw {
            let (x0, x1) = span(gx, gw, iw);
            let (mut sum, mut n) = ([0u64; 3], 0u64);
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = (y * iw + x) as usize * 4;
                    if let Some(px) = rgba.get(i..i + 3) {
                        for (s, v) in sum.iter_mut().zip(px) {
                            *s += u64::from(*v);
                        }
                        n += 1;
                    }
                }
            }
            out.push(if n == 0 {
                [0, 0, 0]
            } else {
                [0, 1, 2].map(|c| ((sum[c] + n / 2) / n) as u8)
            });
        }
    }
    out
}

/// The pixels `[from, to)` of an axis of `len` pixels that square `i` of `n` covers: at least one.
fn span(i: u32, n: u32, len: u32) -> (u32, u32) {
    let from = (i * len / n.max(1)).min(len.saturating_sub(1));
    let to = ((i + 1) * len / n.max(1)).max(from + 1).min(len.max(1));
    (from, to)
}

/// A row for the tests of the menu and its layout: a map `w` by `h` cells with `players` seats and a small picture
/// of two colours, no file read.
#[cfg(test)]
pub(crate) fn fake_row(id: &str, name: &str, cells: (u32, u32), players: usize) -> MapRow {
    MapRow {
        id: id.to_owned(),
        name: name.to_owned(),
        match_file: format!("{id}_ai"),
        state: MapState::Ready(MapInfo {
            cells,
            players,
            preview: Arc::new(MapPreview {
                w: 4,
                h: 4,
                rgb: (0..16).map(|i| [i * 10, 120, 40]).collect(),
                starts: vec![(0, 0, 3), (1, 3, 0)],
            }),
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
