//! The window before the game (WP11.11v, `docs/rules/menus.md` "While the ground is made"): making the scene, opening the
//! sound and compiling the UI's shader take seconds, so a start that goes on behind a menu does all three on threads. The
//! window opens and shows its fill meanwhile, and can be moved and closed. When the scene and the UI are there the
//! [`Runner`] takes the window over; the sound follows when it comes ([`Runner::take_sound`]).
//!
//! A start without a menu makes the runner first and then the window, as it always did.

use std::thread::JoinHandle;

use sf_audio::AudioSystem;
use sf_ui::UiRenderer;

use super::*;
use crate::fx_sound::start_audio_with;
use crate::settings::{SoundBase, SoundSettings};

/// How long the window sleeps between two looks at its threads.
const LOOK_EVERY: Duration = Duration::from_millis(5);

/// A thread for a part of the start.
pub(super) fn job<T: Send + 'static>(
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
) -> JoinHandle<T> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(work)
        .expect("a thread for the start of the game")
}

/// What `job` made; its panic is this thread's panic, as if the work had been done here. Waits if it is not done.
pub(super) fn joined<T>(job: JoinHandle<T>) -> T {
    job.join()
        .unwrap_or_else(|cause| std::panic::resume_unwind(cause))
}

/// The sound as `audio.ron`, the command line and the saved settings want it.
pub(super) struct Sound {
    pub(super) audio: AudioSystem,
    pub(super) fx: FxSound,
    pub(super) warning: Option<String>,
    pub(super) base: SoundBase,
    /// The settings it was opened with.
    pub(super) saved: SoundSettings,
}

impl Sound {
    pub(super) fn open(root: &std::path::Path, ra: Option<String>, saved: SoundSettings) -> Sound {
        let began = Instant::now();
        let mut audio = AudioSystem::new(root);
        // audio.ron (`--ra-audio` wins over its ra_audio): original audio, spatial numbers, volume, the
        // fight-sound rules. Tested in fx_sound.rs (`start_audio_follows_the_file_on_disk`).
        // The player's saved volumes and Red Alert setting are applied the same way (WP11.5b).
        let (fx, warning, base) = start_audio_with(root, ra, &saved, &mut audio);
        audio.set_music_trace(true);
        lap("sound: device, bank and rules", began);
        Sound {
            audio,
            fx,
            warning,
            base,
            saved,
        }
    }
}

/// What the window has made already when a runner takes it over.
pub(super) struct Opened {
    pub(super) at: Instant,
    pub(super) renderer: Renderer,
    pub(super) ui: UiRenderer,
    pub(super) sound: JoinHandle<Sound>,
}

/// The renderer of the window, its fill shown, with the driver at work on the ground.
pub(super) fn open_renderer(ctx: &Context, options: &Options) -> Result<Renderer, String> {
    let gpu_options = GpuOptions {
        present: options.present,
        // Screenshots copy the window frame out; nothing else needs it.
        capture: options.shots.is_some(),
        first_fill: Some(MenuLook::embedded().dimmed_fill()),
        ..GpuOptions::window()
    };
    println!(
        "renderer: starting ({:?}, {:?})",
        gpu_options.backends, gpu_options.power_preference
    );
    let s = ctx.size();
    let mut renderer = Renderer::for_window(ctx.window().clone(), s.width, s.height, &gpu_options)
        .map_err(|e| e.to_string())?;
    let present = renderer.present_info();
    println!(
        "renderer: {} ({:?}, present {}{})",
        renderer.adapter_summary(),
        renderer.color_format(),
        present.mode,
        present
            .note
            .as_ref()
            .map_or(String::new(), |n| format!(", NOTE: {n}"))
    );
    // The surface shading (WP11.11h) before any model is uploaded: off keeps the detail
    // images out of video memory.
    let mut surface = crate::look_reload::Looks::embedded().surface;
    surface.enabled &= options.surface;
    renderer.set_surface_look(surface);
    // The cures of a wood's cost that `--woods` leaves on (WP11.20w-1).
    renderer.set_foliage_look(options.woods.look(*renderer.foliage_look()));
    // The driver starts on the ground at once, on threads of its own (WP11.11v).
    renderer.start_ground_pipelines(options.msaa);
    Ok(renderer)
}

/// The scene and the UI, each from its own thread.
struct Parts<R, U> {
    scene: Option<JoinHandle<Result<R, String>>>,
    made: Option<R>,
    ui: Option<JoinHandle<U>>,
}

impl<R, U> Parts<R, U> {
    /// Both once both are there; `None` while one is not. A scene that cannot be made is an error as soon as it is known.
    fn look(&mut self) -> Result<Option<(R, U)>, String> {
        if let Some(scene) = self.scene.take_if(|s| s.is_finished()) {
            self.made = Some(joined(scene)?);
        }
        if self.made.is_none() {
            return Ok(None);
        }
        let Some(ui) = self.ui.take_if(|u| u.is_finished()) else {
            return Ok(None);
        };
        Ok(self.made.take().zip(Some(joined(ui))))
    }
}

/// The game from the moment its window is asked for: the window alone, and then the [`Runner`] in it.
pub(crate) struct Boot {
    name: &'static str,
    options: Options,
    failed: Arc<AtomicBool>,
    at: Instant,
    renderer: Option<Renderer>,
    parts: Parts<Runner, UiRenderer>,
    sound: Option<JoinHandle<Sound>>,
    runner: Option<Box<Runner>>,
}

impl Boot {
    /// `scene` makes the runner of these `options`; it starts at once, before the window is there, and so does the sound.
    pub(crate) fn new(
        name: &'static str,
        options: Options,
        saved: SoundSettings,
        failed: Arc<AtomicBool>,
        scene: impl FnOnce() -> Result<Runner, String> + Send + 'static,
    ) -> Self {
        let ra = options.ra_audio.clone();
        let sound = job("sf_game sound", move || {
            Sound::open(sf_engine::AssetRoot::resolve().root(), ra, saved)
        });
        Self {
            name,
            options,
            failed,
            at: Instant::now(),
            renderer: None,
            parts: Parts {
                scene: Some(job("sf_game scene", scene)),
                made: None,
                ui: None,
            },
            sound: Some(sound),
            runner: None,
        }
    }

    fn give_up(&self, ctx: &mut Context, why: &str) {
        eprintln!("{}: {why}", self.name);
        self.failed.store(true, Ordering::Relaxed);
        ctx.request_exit();
    }

    /// Gives the window to the runner when it and the UI are there; until then the window keeps its fill.
    fn look(&mut self, ctx: &mut Context) {
        let parts = match self.parts.look() {
            Ok(parts) => parts,
            Err(why) => return self.give_up(ctx, &why),
        };
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        let Some((mut runner, ui)) = parts else {
            // Again every time, so that a window that changed its size is whole. An error here is the next frame's.
            let _ = renderer.render_fill_with(MenuLook::embedded().dimmed_fill(), |_| {});
            std::thread::sleep(LOOK_EVERY);
            return;
        };
        let (Some(renderer), Some(sound)) = (self.renderer.take(), self.sound.take()) else {
            return;
        };
        runner.open(
            ctx,
            Some(Opened {
                at: self.at,
                renderer,
                ui,
                sound,
            }),
        );
        self.runner = Some(Box::new(runner));
    }
}

impl App for Boot {
    fn on_start(&mut self, ctx: &mut Context) {
        sf_render::trace_start("the window is open");
        self.at = Instant::now();
        match open_renderer(ctx, &self.options) {
            Ok(renderer) => {
                self.parts.ui = Some(job("sf_game ui", crate::hud::ui_renderer(&renderer)));
                self.renderer = Some(renderer);
            }
            Err(e) => self.give_up(ctx, &format!("cannot start the renderer: {e}")),
        }
    }

    fn fixed_update(&mut self, _ctx: &mut Context, _tick: u64) {}

    fn render(&mut self, ctx: &mut Context, alpha: f32) {
        match &mut self.runner {
            Some(runner) => runner.render(ctx, alpha),
            None => self.look(ctx),
        }
    }

    fn on_window_event(&mut self, ctx: &mut Context, event: &winit::event::WindowEvent) -> bool {
        let runner = self.runner.as_mut();
        runner.is_some_and(|r| r.on_window_event(ctx, event))
    }

    fn on_resize(&mut self, ctx: &mut Context, size: Resized) {
        match (&mut self.runner, &mut self.renderer) {
            (Some(runner), _) => runner.on_resize(ctx, size),
            (None, Some(renderer)) => renderer.resize(size.width, size.height),
            (None, None) => {}
        }
    }

    fn on_asset_changed(&mut self, ctx: &mut Context, path: &std::path::Path) {
        if let Some(runner) = &mut self.runner {
            runner.on_asset_changed(ctx, path);
        }
    }

    fn on_exit(&mut self, ctx: &mut Context) {
        // The surface goes before the window. The threads are left: the end of the process ends them.
        self.renderer = None;
        if let Some(runner) = &mut self.runner {
            runner.on_exit(ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    /// Looks until `parts` gives something other than "not yet"; fails after 15 seconds.
    fn wait<R, U>(parts: &mut Parts<R, U>) -> Result<(R, U), String> {
        let end = Instant::now() + Duration::from_secs(15);
        loop {
            if let Some(both) = parts.look()? {
                return Ok(both);
            }
            assert!(Instant::now() < end, "nothing came");
            std::thread::sleep(LOOK_EVERY);
        }
    }

    fn finished<T>(job: &JoinHandle<T>) {
        let end = Instant::now() + Duration::from_secs(15);
        while !job.is_finished() {
            assert!(Instant::now() < end, "the thread is not done");
            std::thread::sleep(LOOK_EVERY);
        }
    }

    /// The runner takes the window over when both are there, whichever comes first, and nothing is lost meanwhile.
    #[test]
    fn the_scene_and_the_ui_are_given_together() {
        for ui_first in [false, true] {
            let ((go_scene, scene), (go_ui, ui)) = (channel::<()>(), channel::<()>());
            let mut parts = Parts {
                scene: Some(job("t", move || {
                    scene.recv().unwrap();
                    Ok(1)
                })),
                made: None,
                ui: Some(job("t", move || {
                    ui.recv().unwrap();
                    2
                })),
            };
            assert_eq!(parts.look(), Ok(None));
            let (first, second) = if ui_first {
                (go_ui, go_scene)
            } else {
                (go_scene, go_ui)
            };
            first.send(()).unwrap();
            if ui_first {
                finished(parts.ui.as_ref().unwrap());
            } else {
                finished(parts.scene.as_ref().unwrap());
            }
            assert_eq!(parts.look(), Ok(None));
            assert_eq!(parts.look(), Ok(None));
            second.send(()).unwrap();
            assert_eq!(wait(&mut parts), Ok((1, 2)));
        }
    }

    /// A map or match file that cannot be read is told at once, also while the UI is not there.
    #[test]
    fn a_scene_that_cannot_be_made_is_told_without_the_ui() {
        let mut parts = Parts::<u8, u8> {
            scene: Some(job("t", || Err("cannot load map x".into()))),
            made: None,
            ui: None,
        };
        assert_eq!(wait(&mut parts), Err("cannot load map x".into()));
    }

    #[test]
    #[should_panic(expected = "the shader")]
    fn a_panic_on_a_thread_is_not_swallowed() {
        let _: u8 = joined(job("t", || panic!("the shader")));
    }

    /// The real scene and the real sound go from thread to thread (a compile-time check).
    #[test]
    fn the_runner_and_the_sound_can_be_made_elsewhere() {
        fn send<T: Send>() {}
        send::<Runner>();
        send::<Sound>();
        send::<UiRenderer>();
    }
}
