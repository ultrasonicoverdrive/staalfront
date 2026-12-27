//! The start of the game while the ground cannot be drawn yet (WP11.11v, `docs/rules/menus.md` "While the ground is made").
//!
//! The driver takes seconds over the shaders of the ground, so its pipelines are made on threads of their own
//! (`sf_render`'s `terrain_pipelines`). With the start menu open the window shows the menu on one colour meanwhile, and the
//! other set-up of the renderer is done in steps, one after each frame. The scene is drawn when all of it can be drawn. A
//! game that is started before that waits, unstepped, behind the loading screen. Everything that is measured or pictured
//! (`--shots`, `--bench`, `--gpu-times`, any start without a menu) does all of it at once and waits for all pipelines first.

use std::thread::JoinHandle;

use super::boot::{Sound, joined};
use super::*;
use crate::menu::Screen;
use sf_render::{GroundState, trace_start};

/// What the start has still to do, in this order. The sample count comes before everything that is built for it and the
/// looks after the terrain (WP0.114c).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Step {
    Samples,
    Icons,
    Ground,
    /// What lies on the ground and over it: decals, smoke, the cell layer.
    Marks,
    Occlusion,
    Haze,
    Bloom,
    /// The models, a part each frame ([`MODEL_UPLOAD_PER_FRAME`]).
    Models,
    /// The build pictures of the HUD, read before the first frame that shows them.
    Pictures,
    /// The scene, its light and the minimap.
    Scene,
    /// Everything is made but the pipelines of the ground.
    Pipelines,
    Done,
}

impl Step {
    /// How many steps are behind this one, of [`Step::ALL`]: what the bar of the loading screen shows.
    pub(super) fn done(self) -> u8 {
        self as u8
    }

    /// The steps there are before [`Step::Done`].
    pub(super) const ALL: u8 = Step::Done as u8;

    pub(super) fn next(self) -> Step {
        use Step as S;
        match self {
            S::Samples => S::Icons,
            S::Icons => S::Ground,
            S::Ground => S::Marks,
            S::Marks => S::Occlusion,
            S::Occlusion => S::Haze,
            S::Haze => S::Bloom,
            S::Bloom => S::Models,
            S::Models => S::Pictures,
            S::Pictures => S::Scene,
            S::Scene => S::Pipelines,
            S::Pipelines | S::Done => self,
        }
    }
}

/// How long a frame of the start spends on uploading models before the next one is drawn (a set that is one mesh longer
/// finishes that mesh). Not of the look: it only shapes how the loading is spread, so it is a constant.
pub(super) const MODEL_UPLOAD_PER_FRAME: std::time::Duration = std::time::Duration::from_millis(12);

/// How far the start is. A runner without a window has nothing to wait for.
pub(super) struct Start {
    pub(super) step: Step,
    /// What a frame of [`Step::Models`] may spend: [`MODEL_UPLOAD_PER_FRAME`], a test sets another.
    pub(super) model_budget: std::time::Duration,
    /// Why the ground will never be drawn.
    pub(super) error: Option<String>,
    /// Which first frames the trace has told: the menu, the scene behind it, the match.
    told: [bool; 3],
    /// The ground and the mip chains of the models, being made on their threads ([`Step::Ground`]).
    pub(super) ground: Option<JoinHandle<(sf_render::MadeGround, sf_render::ModelMips)>>,
    /// The same for a scene that was left while they were being made. The next ones start when these are done, so that
    /// however fast the player chooses there is one pair of threads and one ground in the making.
    pub(super) left: Option<JoinHandle<(sf_render::MadeGround, sf_render::ModelMips)>>,
    /// The sound, being opened on its thread.
    pub(super) sound: Option<JoinHandle<Sound>>,
}

impl Start {
    pub(super) fn done() -> Self {
        Self {
            step: Step::Done,
            model_budget: MODEL_UPLOAD_PER_FRAME,
            error: None,
            told: [false; 3],
            ground: None,
            left: None,
            sound: None,
        }
    }

    /// The scene can be drawn, so a game can be played.
    pub(super) fn ready(&self) -> bool {
        self.step == Step::Done
    }

    /// A new scene came in. While the set-up is under way it is the steps that give it to the renderer, from the ground on:
    /// says whether that is so.
    pub(super) fn takes_new_scene(&mut self) -> bool {
        let under_way = self.step < Step::Pipelines;
        if under_way {
            self.step = self.step.min(Step::Ground);
            // Of the scene that was left. There is no ground beside one that is `left` (`ground_may_start`).
            if let Some(ground) = self.ground.take() {
                self.left = Some(ground);
            }
        }
        under_way
    }

    /// Whether the ground can be started: the threads of a scene that was left are done. What they made is dropped.
    pub(super) fn ground_may_start(&mut self) -> bool {
        self.left.take_if(|left| left.is_finished());
        self.left.is_none()
    }

    /// Tells the trace of the first frames of each kind; called after a frame was drawn.
    pub(super) fn tell_frame(&mut self, menu_open: bool) {
        let shown = [
            (menu_open, "first frame with the menu"),
            (
                menu_open && self.ready(),
                "first frame with the scene behind the menu",
            ),
            (!menu_open && self.ready(), "first frame of the match"),
        ];
        for (told, (shown, text)) in self.told.iter_mut().zip(shown) {
            if shown && !*told {
                *told = true;
                trace_start(text);
            }
        }
    }
}

/// Whether the start goes on behind the menu, instead of all at once before the first frame.
pub(crate) fn behind_the_menu(options: &Options, menu_open: bool) -> bool {
    let counted = options.shots.is_some() || options.bench.is_some() || options.gpu_times;
    !counted && (menu_open || options.loading_screen)
}

/// Whether the menus belong to the scene of `options` (WP11.5a): to those a player plays.
pub(super) fn has_menus(options: &Options) -> bool {
    matches!(options.scene, Scene::Sandbox | Scene::Match) && options.bench.is_none()
}

/// Whether the game of `options` opens on its start menu.
pub(crate) fn opens_on_menu(options: &Options) -> bool {
    has_menus(options) && options.menu
}

impl Runner {
    /// Everything the start still has to do, now, and all pipelines of the ground.
    pub(super) fn start_at_once(&mut self, root: &std::path::Path) -> Result<(), String> {
        while self.start.step < Step::Pipelines {
            self.start_step(root, true);
        }
        if let Some(renderer) = &mut self.renderer {
            renderer.finish_ground_pipelines()?;
        }
        self.look_at_ground();
        self.start.error.clone().map_or(Ok(()), Err)
    }

    /// After a frame: the next step of the start, or a look whether the ground is there.
    pub(super) fn go_on_starting(&mut self, root: &std::path::Path) {
        self.take_sound(false);
        if self.start.step < Step::Pipelines {
            self.start_step(root, false);
        } else if !self.start.ready() && self.start.error.is_none() {
            self.look_at_ground();
            self.ground_was_seen();
        }
    }

    /// Tells the loading screen how far the start is.
    pub(super) fn show_progress(&mut self) {
        let now_ms = self.now_ms();
        self.menu
            .set_loading(self.start.step.done(), Step::ALL, now_ms);
    }

    /// Takes the sound from its thread when it is there; with `wait` it stays until it is.
    pub(super) fn take_sound(&mut self, wait: bool) {
        let sound = self.start.sound.take_if(|s| wait || s.is_finished());
        if let Some(sound) = sound {
            self.use_sound(joined(sound));
        }
    }

    /// Asks the renderer whether it can draw the ground of the scene in force.
    fn look_at_ground(&mut self) {
        if self.start.step >= Step::Pipelines
            && let Some(renderer) = &mut self.renderer
        {
            let state = renderer.poll_ground();
            self.note_ground(state);
        }
    }

    pub(super) fn note_ground(&mut self, state: GroundState) {
        let was_ready = self.start.ready();
        self.start.error = None;
        self.start.step = Step::Pipelines;
        match state {
            GroundState::Ready => {
                self.start.step = Step::Done;
                if !was_ready {
                    trace_start("the ground can be drawn");
                }
            }
            GroundState::Waiting => {}
            GroundState::Failed(why) => {
                eprintln!("sf_game: the ground cannot be drawn: {why}");
                self.failed.store(true, Ordering::Relaxed);
                self.start.error = Some(why);
            }
        }
        // Until the scene is drawn there is only the menu on its colour.
        self.hud
            .set_hidden(self.options.no_hud || !self.start.ready());
    }

    /// The game behind the loading screen starts now that the ground is there, or is refused now that it never will be;
    /// on another menu a failure is said.
    pub(super) fn ground_was_seen(&mut self) {
        let failed = self.start.error.is_some();
        if !self.start.ready() && !failed {
            return;
        }
        if self.menu.screen() == Some(Screen::Loading) {
            self.menu.close_over_load();
            // Its settle window counts from the start of the game, not from the wait.
            self.reset_announcer();
            self.play();
        } else if failed {
            let words = &MenuLook::embedded().loading;
            self.menu.say(words.failed.as_str(), true);
        }
    }

    /// Lets the scene that stands ready be played: its sim runs, or, while the ground cannot be drawn, the loading screen
    /// opens and the sim stays unstarted. If it never can, the start menu says so: `false`.
    pub(super) fn play(&mut self) -> bool {
        self.look_at_ground();
        if self.start.error.is_some() {
            self.menu.open_start();
            let words = &MenuLook::embedded().loading;
            self.menu.say(words.failed.as_str(), true);
            self.sim.set_paused(true);
            return false;
        }
        if !self.start.ready() {
            self.menu.open_loading();
            return true;
        }
        // Held if the loading screen was left for the start menu before.
        self.sim.set_paused(false);
        self.sim.start();
        self.pristine = false;
        true
    }

    /// A game was loaded or a replay chosen over a menu: the menu closes, unless the loading screen is what is open now.
    pub(super) fn close_menu_over_load(&mut self) {
        if self.start.ready() {
            self.menu.close_over_load();
        }
    }
}
