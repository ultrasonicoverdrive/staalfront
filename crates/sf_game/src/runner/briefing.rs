//! The runner's side of the briefing (WP12.8-7): while one plays, the frame is the cutscene and nothing else. The
//! mission is not loaded until it ends, so no tick of it runs.

use std::time::Instant;

use sf_cutscene::Key;
use sf_cutscene::render::CutsceneRenderer;
use sf_engine::{Action, Context, winit::event::MouseButton};

use super::Runner;
use crate::briefing::{Briefing, BriefingLook, duck, key_of, unduck};
use crate::campaign_list;

/// The frames a picture of `--shots` waits after its seek.
const SETTLE_FRAMES: u32 = 4;

/// The briefing that plays. Of the program, not of a scene.
#[derive(Default)]
pub(super) struct BriefingHost {
    pub(super) playing: Option<Briefing>,
    renderer: Option<CutsceneRenderer>,
    /// The music volume to give back.
    music: Option<f32>,
    /// Since the runner saw its first briefing frame; the player's clock.
    clock: Option<Instant>,
    /// `--briefing` was looked at.
    asked: bool,
    /// `--shots`: the picture that is next, and the frames since its seek.
    shot: (usize, u32),
}

impl Runner {
    /// `--briefing <mission id>`: that mission is started from the first frame, with its briefing.
    pub(super) fn open_asked_briefing(&mut self) {
        if std::mem::replace(&mut self.briefing.asked, true) {
            return;
        }
        let Some(id) = &self.options.briefing else {
            return;
        };
        match self.campaign.campaign.index_of(id) {
            Some(index) => self.start_mission(index),
            None => eprintln!("sf_game: --briefing {id}: no such mission"),
        }
    }

    /// Starts the briefing of mission `index` if it has one that can be played. A broken or missing one is skipped
    /// with a warning.
    pub(super) fn start_briefing(&mut self, index: usize) -> bool {
        let Some(scene) = self
            .campaign
            .campaign
            .missions
            .get(index)
            .and_then(|m| m.scene.as_deref())
        else {
            return false;
        };
        let assets = sf_engine::AssetRoot::resolve().root().to_path_buf();
        let file = campaign_list::file_of(scene, &assets);
        match Briefing::load(index, &file, &assets) {
            Ok(briefing) => {
                self.sim.set_paused(true);
                self.pointer.cancel();
                if let Some(audio) = &mut self.audio {
                    self.briefing.music = Some(duck(audio));
                }
                self.briefing.playing = Some(briefing);
                self.briefing.shot = (0, 0);
                if let Some(renderer) = &mut self.briefing.renderer {
                    renderer.forget_pictures();
                }
                true
            }
            Err(e) => {
                eprintln!("sf_game: warning: the briefing is skipped: {e}");
                false
            }
        }
    }

    /// The briefing ended or was skipped: the mission starts.
    pub(super) fn end_briefing(&mut self) {
        let Some(briefing) = self.briefing.playing.take() else {
            return;
        };
        if let Some(audio) = &mut self.audio {
            audio.stop_line();
            if let Some(before) = self.briefing.music.take() {
                unduck(audio, before);
            }
        }
        if let Some(renderer) = &mut self.briefing.renderer {
            renderer.forget_pictures();
        }
        self.play_mission(briefing.mission);
    }

    /// One frame of the briefing: keys, sound, picture. `false` when `--shots` is done with it or cannot go on.
    pub(super) fn briefing_frame(&mut self, ctx: &mut Context, now: Instant) -> bool {
        let shots = self.options.shots.clone();
        let times = &BriefingLook::embedded().shot_times_ms;
        let clock = *self.briefing.clock.get_or_insert(now);
        let Some(briefing) = &mut self.briefing.playing else {
            return true;
        };
        if ctx.actions().pressed(Action::ToggleFullscreen) {
            ctx.toggle_fullscreen();
        }
        if shots.is_none() {
            for key in ctx.input().keys_pressed_now() {
                if let Some(key) = key_of(key) {
                    briefing.press(key);
                }
            }
            if ctx.input().button_pressed(MouseButton::Left) {
                briefing.press(Key::Click);
            }
        }
        briefing.update(
            now.duration_since(clock).as_millis() as u64,
            &mut self.audio,
        );
        if let Some(audio) = &mut self.audio {
            audio.update();
        }
        let Some(renderer) = &mut self.renderer else {
            return true;
        };
        let cutscenes = match &mut self.briefing.renderer {
            Some(c) => c,
            none => {
                let gpu = renderer.gpu();
                none.insert(CutsceneRenderer::new(
                    &gpu.device,
                    &gpu.queue,
                    renderer.color_format(),
                    sf_engine::AssetRoot::resolve().root().to_path_buf(),
                ))
            }
        };
        let (next, settled) = &mut self.briefing.shot;
        if *settled == 0 {
            // The first frame of a briefing decodes its pictures.
            if *next == 0 {
                let started = Instant::now();
                cutscenes.preload_pictures(briefing.player.scene());
                println!(
                    "briefing: pictures loaded in {:.0} ms",
                    started.elapsed().as_secs_f64() * 1e3
                );
                for (path, why) in cutscenes.failed_pictures() {
                    eprintln!("sf_game: briefing: picture {path}: {why}");
                }
            }
            if shots.is_some()
                && let Some(&at) = times.get(*next)
            {
                briefing.player.seek(at);
                briefing.player.pause();
            }
        }
        *settled += 1;
        let capture = shots.is_some() && *settled == SETTLE_FRAMES;
        if capture {
            renderer.capture_next_frame();
        }
        let mut hud = briefing.hud();
        hud.paused &= shots.is_none();
        let state = briefing.player.sample();
        let scene = briefing.player.scene();
        if let Err(e) = renderer.render_with(|t| cutscenes.render(t, scene, &state, Some(&hud))) {
            eprintln!("sf_game: briefing: render failed: {e}");
        }
        if capture && let Some(dir) = &shots {
            let id = &self.campaign.campaign.missions[briefing.mission].id;
            let path = dir.join(format!("briefing_{id}_{}.png", times[*next]));
            let written = renderer
                .take_capture()
                .ok_or_else(|| "the window could not be captured".to_owned())
                .and_then(|image| {
                    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                    sf_render::image::write_png(&path, &image).map_err(|e| e.to_string())
                });
            if let Err(e) = written {
                eprintln!("sf_game: --shots: {e}");
                return false;
            }
            println!("shot: {} (tick {})", path.display(), self.snap.tick());
            *next += 1;
            *settled = 0;
            return *next < times.len();
        }
        if briefing.player.is_finished() && shots.is_none() {
            self.end_briefing();
        }
        true
    }
}
