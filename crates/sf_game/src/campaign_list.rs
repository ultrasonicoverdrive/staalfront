//! The missions as the campaign screen shows them (WP12.8-6, `docs/rules/menus.md` "The campaign"): the campaign file
//! ([`sf_data::campaign`]) with what the player has won ([`crate::campaign_progress`]) and what can be played.
//!
//! Here is the rule of what is open; the screen itself is [`crate::menu`], the runner's side `runner/campaign.rs`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use sf_data::campaign::{Campaign, MISSION_DIR};
use sf_data::map::Map;
use sf_data::units::UnitDefs;

use crate::matchplay;

/// How a mission stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissionState {
    /// The campaign names no mission file for it yet.
    NotBuilt,
    /// Its turn has come, but its file or its map cannot be played. The reason is on stderr.
    Broken,
    /// The mission before it has not been won.
    Locked,
    /// It can be played and has not been won.
    Open,
    /// Won. It can be played again.
    Done,
}

/// One mission of the campaign screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionRow {
    /// Its id in the campaign file (`F1-M01`): what the progress file holds.
    pub id: String,
    pub title: String,
    pub place: String,
    pub about: String,
    pub state: MissionState,
}

impl MissionRow {
    /// Start works on it.
    pub fn startable(&self) -> bool {
        matches!(self.state, MissionState::Open | MissionState::Done)
    }
}

/// How the mission that was just played ended: what the result screen shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionEnd {
    pub title: String,
    pub won: bool,
    /// The last message of the mission when it came with the end; `None` = the screen's own sentence.
    pub closing: Option<String>,
    /// The game time at the end (`12:34`).
    pub time: String,
    pub own_losses: u64,
    pub enemy_losses: u64,
    /// The mission Continue starts, an index into the campaign; `None` = Continue opens the list.
    pub next: Option<usize>,
    /// The win could not be written.
    pub unsaved: bool,
}

/// The missions of `campaign` in order, with `done` the ids that were won. A mission is open when it is the first or the
/// one before it was won, and stays open once it was won itself. `playable` says whether a mission file can be played;
/// it is asked only for missions that are not locked (it reads files).
pub fn rows(
    campaign: &Campaign,
    done: &BTreeSet<String>,
    playable: &dyn Fn(&str) -> Result<(), String>,
) -> Vec<MissionRow> {
    let mut before = true;
    campaign
        .missions
        .iter()
        .map(|m| {
            let won = done.contains(&m.id);
            let unlocked = before || won;
            before = won;
            let state = match &m.mission {
                None => MissionState::NotBuilt,
                Some(_) if !unlocked => MissionState::Locked,
                Some(file) => match playable(file) {
                    Err(e) => {
                        eprintln!("sf_game: mission {} cannot be played: {e}", m.id);
                        MissionState::Broken
                    }
                    Ok(()) if won => MissionState::Done,
                    Ok(()) => MissionState::Open,
                },
            };
            MissionRow {
                id: m.id.clone(),
                title: m.title.clone(),
                place: m.place.clone(),
                about: m.about.clone(),
                state,
            }
        })
        .collect()
}

/// The mission Continue starts after the one at `index`: the next one, if it can be played.
pub fn next_after(rows: &[MissionRow], index: usize) -> Option<usize> {
    let next = index + 1;
    rows.get(next).filter(|r| r.startable()).map(|_| next)
}

/// The name of a mission file relative to the assets, as a save's identity and a command record name it
/// (`missions/f1_m01.ron`).
pub fn name_under_assets(mission: &str) -> &str {
    mission.strip_prefix(MISSION_DIR).unwrap_or(mission)
}

/// Where the mission file lies.
pub fn file_of(mission: &str, assets: &Path) -> PathBuf {
    assets.join(name_under_assets(mission))
}

/// Whether the mission file can be played: the checks the game makes when it starts it (`matchplay`), as the map list
/// makes them (`map_list`), but for the computer opponent, which a mission need not have.
pub fn check_mission(mission: &str, assets: &Path, defs: &UnitDefs) -> Result<(), String> {
    let def = matchplay::load(&file_of(mission, assets))?;
    let map = Map::load(&matchplay::map_dir(&def, assets))
        .map_err(|e| format!("map {}: {e}", def.map))?;
    let cells = map.size_in_cells();
    matchplay::check(&def, defs, cells, crate::commands::LOCAL_PLAYER)?;
    matchplay::prop_rules(&def, defs, assets, cells)?;
    Ok(())
}

/// A row for the tests of the menu and its layout.
#[cfg(test)]
pub(crate) fn fake_row(n: usize, state: MissionState) -> MissionRow {
    MissionRow {
        id: format!("F1-M{n:02}"),
        title: format!("Mission title {n}"),
        place: "A place of at most forty characters here".to_owned(),
        about: format!(
            "Mission {n}: one line of what it is about, as long as the campaign file lets such a line be, a hundred."
        )
        .chars()
        .take(sf_data::campaign::MAX_ABOUT)
        .collect(),
        state,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use MissionState::{Broken, Done, Locked, NotBuilt, Open};

    /// The shipped campaign with a file for the first `n` missions.
    fn with_files(n: usize) -> Campaign {
        let mut c = Campaign::embedded_f1();
        for (i, m) in c.missions.iter_mut().enumerate() {
            m.mission = (i < n).then(|| format!("assets/missions/m{i}.ron"));
        }
        c
    }

    fn states(c: &Campaign, done: &[&str]) -> Vec<MissionState> {
        let done = done.iter().map(|s| (*s).to_owned()).collect();
        rows(c, &done, &|_| Ok(()))
            .iter()
            .map(|r| r.state)
            .collect()
    }

    #[test]
    fn a_mission_opens_when_the_one_before_it_is_won() {
        let c = with_files(3);
        assert_eq!(states(&c, &[])[..4], [Open, Locked, Locked, NotBuilt]);
        assert_eq!(states(&c, &["F1-M01"])[..4], [Done, Open, Locked, NotBuilt]);
        // The last one with a file is won: the next is not built, not open.
        assert_eq!(
            states(&c, &["F1-M01", "F1-M02", "F1-M03"])[..4],
            [Done, Done, Done, NotBuilt]
        );
        // A mission that was won stays open, whatever the one before it says.
        assert_eq!(states(&c, &["F1-M03"])[..3], [Open, Locked, Done]);
        // Nothing is built: nothing is open, and nothing says "locked", which would promise a mission.
        assert!(states(&with_files(0), &[]).iter().all(|s| *s == NotBuilt));
    }

    #[test]
    fn a_file_that_cannot_be_played_is_broken_and_only_open_missions_are_looked_at() {
        let c = with_files(3);
        let asked = std::cell::RefCell::new(Vec::new());
        let rows = rows(&c, &BTreeSet::new(), &|f| {
            asked.borrow_mut().push(f.to_owned());
            Err("no".into())
        });
        assert_eq!(rows[0].state, Broken);
        assert!(!rows[0].startable());
        assert_eq!(rows[1].state, Locked);
        assert_eq!(*asked.borrow(), ["assets/missions/m0.ron"]);
        let (r, m) = (&rows[0], &c.missions[0]);
        assert_eq!(
            (&r.id, &r.title, &r.place, &r.about),
            (&m.id, &m.title, &m.place, &m.about)
        );
    }

    #[test]
    fn continue_goes_to_the_next_mission_only_when_it_can_be_played() {
        let row = |s| fake_row(1, s);
        let list = [row(Done), row(Open), row(NotBuilt)];
        assert_eq!(next_after(&list, 0), Some(1));
        assert_eq!(next_after(&list, 1), None, "not built");
        assert_eq!(next_after(&list, 2), None, "the last one");
        assert_eq!(next_after(&[row(Open), row(Locked)], 0), None);
    }

    #[test]
    fn the_file_of_a_mission_lies_under_the_assets() {
        let file = "assets/missions/f1_m01.ron";
        assert_eq!(name_under_assets(file), "missions/f1_m01.ron");
        assert_eq!(
            file_of(file, Path::new("root")),
            Path::new("root").join("missions/f1_m01.ron")
        );
    }

    /// The shipped rule on a real file: a mission of the repository passes, one that is not there does not.
    #[test]
    fn check_mission_reads_the_file_and_its_map() {
        let root = sf_engine::AssetRoot::resolve().root().to_path_buf();
        let defs = UnitDefs::embedded();
        check_mission(
            "assets/scenarios/trigger_hold_defs/mission.ron",
            &root,
            &defs,
        )
        .unwrap();
        assert!(check_mission("assets/missions/no_such.ron", &root, &defs).is_err());
        // Every mission the shipped campaign names can be played.
        for m in Campaign::embedded_f1().missions {
            if let Some(file) = &m.mission {
                check_mission(file, &root, &defs).unwrap_or_else(|e| panic!("{}: {e}", m.id));
            }
        }
    }
}
