//! The staged scene behind the start menu (WP11.17d, `docs/rules/menus.md` "The backdrop").
//!
//! The scene is a match of its own (`menu_backdrop.ron`), built with a sim that only steps when told to: it runs to
//! the hold tick and then stands. It is never played: whatever the menu starts builds a new scene from the options of
//! the session, which this module leaves as they were.

use super::*;
use crate::backdrop::Backdrop;
use crate::sim_thread::Pacing;

/// Where the runner is with the backdrop.
#[derive(Default)]
pub(super) struct Stage {
    /// This session's start menu has a backdrop: "Main menu" brings it back.
    enabled: bool,
    /// The scene in force is the backdrop.
    pub(super) shown: bool,
    /// When it came on screen: the clock of the drift.
    since: Option<Instant>,
}

/// The options that build the backdrop, from those of the session.
fn options_for(session: &Options, look: &Backdrop) -> Options {
    let mut o = session.clone();
    o.scene = Scene::Match;
    let assets = sf_engine::AssetRoot::resolve().root().to_path_buf();
    o.match_file = Some(Some(assets.join(&look.scene)));
    // The staged light is put in force by `build`: no option names it.
    o.light = None;
    // The whole scene is seen: it is a picture, nobody's view of a game.
    o.reveal = true;
    o.ai_level = None;
    o.replay = None;
    o.load = None;
    o.save_at = None;
    o.record = None;
    o.waves = None;
    o
}

/// A runner for the backdrop that has run to its hold tick.
fn build(
    session: &Options,
    lod: LodConfig,
    failed: Arc<AtomicBool>,
    base: &SimConfig,
) -> Result<Runner, String> {
    let look = Backdrop::embedded();
    let options = options_for(session, look);
    let map = make_map(&options)?;
    let manual = SimConfig {
        pacing: Pacing::Manual,
        ..base.clone()
    };
    let mut runner = Runner::with_sim(options, map, lod, None, failed, manual)?;
    runner.light = crate::light_state::LightState::staged(&look.light)?;
    if session.grade.is_none() {
        runner.grade.choose(runner.light.grade_name());
    }
    // A match has run its first tick already (its objects enter on it).
    let run = u32::try_from(runner.snap.tick().0).unwrap_or(u32::MAX);
    runner.sim.advance(look.hold_tick.saturating_sub(run));
    Ok(runner)
}

impl Runner {
    /// The runner a session starts with. The plain game, which opens on its start menu, gets the backdrop; if that
    /// cannot be built it says why and the menu lies over the sandbox, as before.
    pub(crate) fn launch(
        options: Options,
        lod: LodConfig,
        pack: Option<LoadedPack>,
        failed: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        let plain = ground_start::opens_on_menu(&options)
            && options.scene == Scene::Sandbox
            && options.match_file.is_none()
            && options.map_dir.is_none()
            && pack.is_none();
        if plain {
            let sim = sim_config(&options);
            let began = Instant::now();
            match build(&options, lod, failed.clone(), &sim) {
                Ok(mut runner) => {
                    runner.options = options;
                    runner.sim_config = sim;
                    runner.pristine = false;
                    runner.stage.enabled = true;
                    runner.show_stage(true);
                    lap("backdrop of the start menu", began);
                    return Ok(runner);
                }
                Err(e) => eprintln!("sf_game: no backdrop for the start menu: {e}"),
            }
        }
        let map = make_map(&options)?;
        Runner::new(options, map, lod, pack, failed)
    }

    /// Whether the game's HUD is neither built nor drawn this frame.
    pub(super) fn hud_hidden(&self) -> bool {
        self.options.no_hud || !self.start.ready() || self.menu.over_start()
    }

    /// Says whether the scene in force is the backdrop.
    pub(super) fn show_stage(&mut self, on: bool) {
        self.stage.shown = on;
        self.stage.since = None;
        self.menu.set_backdrop(on);
    }

    /// Back to the start menu from a game: the game is over and the backdrop takes its place.
    pub(super) fn enter_backdrop(&mut self) {
        if !self.stage.enabled || self.stage.shown {
            return;
        }
        let began = Instant::now();
        match build(
            &self.options,
            self.lod,
            self.failed.clone(),
            &self.sim_config,
        ) {
            Ok(fresh) => {
                // The game that ends here keeps its own record (`--record`).
                if self.options.record.is_some() {
                    self.record_restarts += 1;
                    let exit = self.sim.stop().clone();
                    self.write_record(&exit, Some(self.record_restarts));
                }
                let options = self.options.clone();
                self.replace_scene(fresh, options);
                self.attach_scene();
                self.apply_look_settings();
                self.pristine = false;
                self.show_stage(true);
                self.refresh_last_match();
                lap("backdrop on the way back to the start menu", began);
            }
            Err(e) => eprintln!("sf_game: no backdrop for the start menu: {e}"),
        }
    }

    /// Holds the camera on the backdrop, with its slow drift; `false` when another scene is in force. The drift is
    /// left out in pictures, with "Reduce motion" and on a software adapter.
    pub(super) fn pose_stage(&mut self, now: Instant) -> bool {
        if !self.stage.shown || self.bench.is_some() {
            return false;
        }
        let since = *self.stage.since.get_or_insert(now);
        let software = self
            .renderer
            .as_ref()
            .is_none_or(|r| r.adapter_summary().contains("[Cpu"));
        let drift = !software && self.shots.is_none() && !self.menu.settings().reduce_motion;
        let camera = Backdrop::embedded().camera;
        let focus = camera.focus_at(now.duration_since(since).as_secs_f64(), drift);
        // The sim is held: what the effects draw from the match clock runs on this one instead.
        // Pictures are reproducible: their clock stands at 0.
        let moving = if self.menu.settings().reduce_motion || self.shots.is_some() {
            0.0
        } else {
            now.duration_since(since).as_secs_f64()
        };
        self.fx.set_held_seconds(moving);
        // Zoom first: setting the focus puts the pivot on the ground at the zoom's clearance.
        self.camera.set_zoom(camera.zoom);
        self.camera.set_focus(DVec2::new(focus.0, focus.1));
        true
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sf_sim::Tick;

    use super::super::quick_save_tests::click;
    use super::*;
    use crate::menu::{Item, Screen};

    const WAIT: Duration = Duration::from_secs(120);

    fn plain() -> Runner {
        let o = Options::parse(crate::args::Preset::Game, std::iter::empty());
        let lod = sf_render::TerrainConfig::embedded().lod;
        Runner::launch(o, lod, None, Arc::new(AtomicBool::new(false))).expect("a runner")
    }

    /// The backdrop is in force: run to its hold tick and standing, under a start menu without a HUD.
    fn on_backdrop(r: &Runner) {
        let hold = Tick(u64::from(Backdrop::embedded().hold_tick));
        assert!(r.stage.shown && r.menu.backdrop_front().is_some());
        assert!(r.hud_hidden(), "no HUD behind the start menu");
        r.sim.wait_for_tick(hold, WAIT).expect("the hold tick");
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(r.sim.latest().tick(), hold, "the scene is held");
    }

    #[test]
    fn a_game_from_the_menu_inherits_nothing_from_the_backdrop_and_main_menu_brings_it_back() {
        let mut r = plain();
        on_backdrop(&r);
        assert_eq!(r.light.name(), "menu_dusk");
        assert_eq!(r.grade.name(), "low_dusk");
        // The held clock runs, so that leaving the backdrop has something to reset.
        let began = Instant::now();
        r.pose_stage(began);
        r.pose_stage(began + Duration::from_secs(5));
        assert_eq!(r.fx.held_seconds(), 5.0);
        // The session's options are the player's, not the backdrop's.
        let o = &r.options;
        assert_eq!(o.scene, Scene::Sandbox);
        assert!(o.match_file.is_none() && o.light.is_none() && !o.reveal);
        assert!(!r.pristine, "the staged scene is never played");
        // Settings over the start menu: still no HUD, and the panel is back in the middle.
        click(&mut r, Item::OpenSettings);
        assert!(r.hud_hidden() && r.menu.backdrop_front().is_none());
        click(&mut r, Item::Back);

        click(&mut r, Item::StartMatch);
        assert!(!r.stage.shown && !r.menu.is_open() && !r.hud_hidden());
        assert_eq!(r.options.scene, Scene::Match);
        assert!(r.options.match_file == Some(None) && r.options.light.is_none());
        assert!(!r.options.reveal);
        assert_eq!(r.light.name(), "clear_day");
        assert_eq!(r.grade.name(), "clear_day");
        assert_eq!(r.fx.held_seconds(), 0.0);
        r.sim.wait_for_tick(Tick(2), WAIT).expect("the match runs");

        let out = r.menu.open_pause();
        let _ = r.apply_to_game(out);
        assert!(!r.hud_hidden(), "the pause menu keeps the HUD");
        click(&mut r, Item::MainMenu);
        assert_eq!(r.menu.screen(), Some(Screen::Start));
        on_backdrop(&r);
        assert_eq!(r.light.name(), "menu_dusk");
        assert_eq!(
            r.options.scene,
            Scene::Match,
            "the session's own options stay"
        );
        click(&mut r, Item::StartSandbox);
        assert!(!r.stage.shown && r.options.scene == Scene::Sandbox);
        // The sandbox of the menu shows none of the development landmarks.
        assert!(r.options.units == 0 && r.scene_markers().is_empty());
    }

    #[test]
    fn the_held_scene_moves_on_its_own_clock() {
        let mut r = plain();
        let began = Instant::now();
        assert!(r.pose_stage(began));
        assert!(r.pose_stage(began + Duration::from_secs(5)));
        assert_eq!(r.fx.held_seconds(), 5.0);
    }

    #[test]
    fn in_pictures_the_held_clock_stands() {
        let args = ["--menu", "start", "--shots", "out"].map(str::to_owned);
        let o = Options::parse(crate::args::Preset::Game, args);
        let lod = sf_render::TerrainConfig::embedded().lod;
        let mut r =
            Runner::launch(o, lod, None, Arc::new(AtomicBool::new(false))).expect("a runner");
        let began = Instant::now();
        assert!(r.pose_stage(began));
        assert!(r.pose_stage(began + Duration::from_secs(5)));
        assert_eq!(r.fx.held_seconds(), 0.0);
    }

    #[test]
    fn a_named_run_has_no_backdrop() {
        let o = Options::parse(crate::args::Preset::Game, ["--sandbox".to_owned()]);
        let lod = sf_render::TerrainConfig::embedded().lod;
        let r = Runner::launch(o, lod, None, Arc::new(AtomicBool::new(false))).expect("a runner");
        assert!(!r.stage.shown && !r.stage.enabled);
        assert!(
            !r.scene_markers().is_empty(),
            "a dev run keeps its landmarks"
        );
    }
}
