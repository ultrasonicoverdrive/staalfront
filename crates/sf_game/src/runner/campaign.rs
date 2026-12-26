//! The campaign, the runner's side (WP12.8-6, docs/rules/menus.md "The campaign"): hands the missions to the menu,
//! starts one, sees that it ended, writes the progress once and opens the result. The rows are
//! [`crate::campaign_list`], the file [`crate::campaign_progress`], the screens [`crate::menu`].

use sf_data::campaign::Campaign;
use sf_data::units::UnitDefs;

use super::{Runner, Scene};
use crate::campaign_list::{self, MissionEnd, MissionRow};
use crate::campaign_progress::{ProgressStore, Trouble};
use crate::commands::LOCAL_PLAYER;
use crate::match_view::{Standing, clock, standing_of};
use crate::menu_look::MenuLook;

/// The campaign that is played and what the player won of it. Belongs to the program, not to a scene.
pub(super) struct CampaignHost {
    pub(super) campaign: Campaign,
    pub(super) progress: ProgressStore,
}

impl CampaignHost {
    /// The shipped campaign; the progress is kept nowhere until the settings file is known.
    pub(super) fn shipped() -> CampaignHost {
        CampaignHost {
            campaign: Campaign::embedded_f1(),
            progress: ProgressStore::new(None),
        }
    }

    /// The campaign's missions as they stand now. Reads the files of the missions that are not locked.
    fn rows(&self) -> Vec<MissionRow> {
        let assets = sf_engine::AssetRoot::resolve().root().to_path_buf();
        let defs = UnitDefs::embedded();
        campaign_list::rows(
            &self.campaign,
            &self.progress.done(&self.campaign.id),
            &|file| campaign_list::check_mission(file, &assets, &defs),
        )
    }
}

/// How far the end of the scene's mission is. A new scene starts at `Playing`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum EndStage {
    /// No result was seen.
    #[default]
    Playing,
    /// A mission of the campaign ended: the win is written, its result is about to open.
    Ending {
        /// The mission, an index into the campaign.
        mission: usize,
        /// What the player and the others had lost in the frame that saw the end.
        losses: (u64, u64),
    },
    /// The result was opened.
    Shown,
    /// Not the campaign's: another match, a replay, or a game that was loaded with its result. The banner says it.
    Other,
}

impl Runner {
    /// The campaign screen opened: reads the progress file once and hands the missions to the menu. Never per frame.
    pub(super) fn refresh_campaign(&mut self) {
        self.campaign.progress.refresh();
        let rows = self.campaign.rows();
        self.menu.set_campaign(
            &self.campaign.campaign.title,
            rows,
            self.campaign.progress.trouble(),
        );
    }

    /// "Start" of the campaign screen and "Continue" of a result: mission `index` of the campaign.
    ///
    /// The briefing plays first (WP12.8-7) and calls [`Runner::play_mission`] when it ends or is skipped. "Try
    /// again" does not come here (it is a restart of the match), so a briefing is not played twice for one mission.
    pub(super) fn start_mission(&mut self, index: usize) {
        if !self.start_briefing(index) {
            self.play_mission(index);
        }
    }

    /// Plays the mission file of mission `index` from its start. When it cannot be played the list comes back and says
    /// so, without a path (the reason is on stderr).
    pub(super) fn play_mission(&mut self, index: usize) {
        let file = self
            .campaign
            .campaign
            .missions
            .get(index)
            .and_then(|m| m.mission.as_deref())
            .map(|m| campaign_list::file_of(m, sf_engine::AssetRoot::resolve().root()));
        let level = self.menu.difficulty().tag();
        let started =
            file.is_some_and(|file| self.begin_with(Some(Scene::Match), level, Some(file)));
        // Without a ground the start menu says that already.
        if !started && self.start.error.is_none() {
            self.menu.open_start();
            let mut out = vec![crate::menu::Outcome::MainMenu];
            out.extend(self.menu.open_campaign());
            self.apply_to_game(out);
            let words = &MenuLook::embedded().campaign;
            self.menu.say(words.cannot_start.as_str(), true);
        }
    }

    /// The mission of the campaign this scene plays, by the name of its match file: so a mission that was saved and
    /// loaded, or started from the command line, is that mission too.
    fn mission_played(&self) -> Option<usize> {
        let name = &self.save_identity.as_ref()?.name;
        self.campaign.campaign.missions.iter().position(|m| {
            m.mission
                .as_deref()
                .is_some_and(|file| campaign_list::name_under_assets(file) == name.as_str())
        })
    }

    /// Once per frame. The first frame with a result writes a win to the progress file, once per match and never for a
    /// replay or a game that was loaded with its result; a win of a mission that was won before changes nothing there.
    /// The result opens some ticks later (`delay_ticks`), in a later frame than the one that saw the end, so that the
    /// messages of the last tick are in; an open menu is waited for.
    pub(super) fn poll_mission_end(&mut self) {
        let Some(result) = self.snap.match_result() else {
            return;
        };
        let won = standing_of(result, LOCAL_PLAYER) == Standing::Victory;
        match self.mission_end {
            EndStage::Playing => {
                let mission = self
                    .mission_played()
                    .filter(|_| self.replay.is_none() && self.menus);
                let Some(mission) = mission else {
                    self.mission_end = EndStage::Other;
                    return;
                };
                if won {
                    let c = &self.campaign.campaign;
                    let (campaign, id) = (c.id.clone(), c.missions[mission].id.clone());
                    self.campaign.progress.win(&campaign, &id);
                }
                self.mission_end = EndStage::Ending {
                    mission,
                    losses: self.snap.match_losses(),
                };
            }
            EndStage::Ending { mission, losses } => {
                let look = &MenuLook::embedded().campaign.result;
                let after = self.snap.tick().0.saturating_sub(result.tick.0);
                if after < u64::from(look.delay_ticks) || self.menu.is_open() {
                    return;
                }
                let next = campaign_list::next_after(&self.campaign.rows(), mission);
                let end = MissionEnd {
                    title: self.campaign.campaign.missions[mission].title.clone(),
                    won,
                    closing: self
                        .mission
                        .last_message(result.tick, look.closing_ticks)
                        .map(str::to_owned),
                    time: clock(result.tick.0),
                    own_losses: losses.0,
                    enemy_losses: losses.1,
                    next,
                    unsaved: won && self.campaign.progress.trouble() == Some(Trouble::Unsaved),
                };
                self.mission_end = EndStage::Shown;
                // "Continue" goes on at the level that was played, also after a load.
                let played = self.options.ai_level.as_deref();
                self.menu.set_difficulty(
                    played
                        .and_then(sf_bridge::Difficulty::from_tag)
                        .unwrap_or_default(),
                );
                let out = self.menu.open_mission_result(end);
                self.apply_to_game(out);
            }
            EndStage::Shown | EndStage::Other => {}
        }
    }

    /// The result the HUD's banner shows: none for a mission of the campaign, whose end has a screen of its own.
    pub(super) fn banner_result(&self) -> Option<sf_sim::MatchResult> {
        match self.mission_end {
            EndStage::Ending { .. } | EndStage::Shown => None,
            EndStage::Playing | EndStage::Other => self.snap.match_result(),
        }
    }
}
