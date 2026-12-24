//! The map choice of the setup screen, the runner's side (WP15.1b-2, docs/rules/menus.md "The map choice"): reads
//! the list when the screen opens and starts the chosen map. The list itself is [`crate::map_list`]; the screen is
//! [`crate::menu`].

use std::path::PathBuf;

use super::{Runner, Scene};
use crate::map_list;
use crate::menu_look::MenuLook;

impl Runner {
    /// The setup screen opened: reads the listing folder once and hands the rows to the menu, which only shows
    /// them. Never called per frame.
    pub(super) fn refresh_maps(&mut self) {
        let assets = sf_engine::AssetRoot::resolve().root().to_path_buf();
        let rows = map_list::read_list(&assets, &MenuLook::embedded().skirmish.preview);
        self.menu.set_map_rows(rows);
    }

    /// "Start" of the setup screen: the match `--match <file> --ai <level>` would start, for the map of row `map`.
    /// A row that is gone or cannot be played starts nothing (the menu never offers one).
    pub(super) fn start_skirmish(&mut self, map: usize, level: &'static str) {
        let Some(row) = self.menu.map_row(map).filter(|r| r.is_ready()) else {
            return;
        };
        let file = PathBuf::from(&row.match_file);
        self.begin_with(Some(Scene::Match), Some(level), Some(file));
    }
}
