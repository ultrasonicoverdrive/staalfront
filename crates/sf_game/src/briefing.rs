//! A campaign mission's briefing inside the game (WP12.8-7, docs/rules/campaign.md "Briefing playback"): the
//! cutscene player, the keys that drive it and where its sound goes. The runner's side is `runner/briefing.rs`.

use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use sf_audio::{AudioSystem, Category};
use sf_cutscene::render::{Hud, HudLine, HudPanel, HudTone};
use sf_cutscene::{Bindings, Key, Ms, Player, SoundEvent, load_file};
use sf_engine::winit::keyboard::KeyCode;

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BriefingLook {
    pub bindings: Bindings,
    pub music_under_voices: f32,
    pub hint: String,
    pub shot_times_ms: Vec<Ms>,
}

impl BriefingLook {
    pub fn embedded() -> &'static BriefingLook {
        static LOOK: OnceLock<BriefingLook> = OnceLock::new();
        LOOK.get_or_init(|| {
            ron::from_str(include_str!("../../../assets/config/briefing.ron"))
                .expect("the shipped briefing.ron parses")
        })
    }
}

/// The player's name for a key the engine saw go down; `None` for a key no binding can name.
pub fn key_of(code: KeyCode) -> Option<Key> {
    match code {
        KeyCode::Escape => Some(Key::Escape),
        KeyCode::Space => Some(Key::Space),
        KeyCode::Enter | KeyCode::NumpadEnter => Some(Key::Enter),
        KeyCode::KeyP => Some(Key::Char('p')),
        _ => None,
    }
}

/// The keys of a frame that the briefing hears, from the keys that went down. None in the frame of the fullscreen
/// key: Alt+Enter would otherwise also go to the next picture.
pub fn heard_keys(fullscreen: bool, pressed: Vec<KeyCode>) -> Vec<Key> {
    if fullscreen {
        return Vec::new();
    }
    pressed.into_iter().filter_map(key_of).collect()
}

/// A briefing that plays, and the mission that starts when it ends.
pub struct Briefing {
    /// The mission, an index into the campaign.
    pub mission: usize,
    pub player: Player,
}

impl Briefing {
    /// Reads the scene `file`; its pictures and voices are named from `assets`. A scene that cannot be read, or
    /// that names a file that is not there, is an error: the mission then starts without it.
    pub fn load(mission: usize, file: &Path, assets: &Path) -> Result<Briefing, String> {
        let loaded = load_file(file, Some(assets)).map_err(|e| e.to_string())?;
        if let Some(missing) = loaded.missing_assets.first() {
            return Err(format!(
                "{} of its files are missing, the first: {missing:?}",
                loaded.missing_assets.len()
            ));
        }
        Ok(Briefing {
            mission,
            player: Player::new(loaded.scene),
        })
    }

    pub fn press(&mut self, key: Key) {
        let look = BriefingLook::embedded();
        if let Some(action) = look.bindings.action(key) {
            self.player.apply(action, look.bindings.seek_step_ms);
        }
    }

    /// Advances to the wall clock `now_ms` and speaks what starts.
    pub fn update(&mut self, now_ms: u64, audio: &mut Option<AudioSystem>) {
        self.player.update(now_ms, &mut |event: &SoundEvent| {
            if let Some(audio) = audio {
                hear(audio, event);
            }
        });
    }

    pub fn hud(&self) -> Hud {
        let total = self.player.duration_ms().max(1) as f32;
        Hud {
            progress: self.player.time_ms() as f32 / total,
            shot_marks: Vec::new(),
            paused: self.player.is_paused(),
            panels: vec![HudPanel {
                tone: HudTone::Dim,
                lines: vec![HudLine::new(
                    BriefingLook::embedded().hint.as_str(),
                    HudTone::Dim,
                )],
            }],
        }
    }
}

/// The briefings carry a voice line per sentence; their music, ambience and effects are notes without files.
fn hear(audio: &mut AudioSystem, event: &SoundEvent) {
    match event {
        SoundEvent::Voice {
            file, offset_ms, ..
        } => audio.play_line(file, Duration::from_millis(*offset_ms as u64)),
        SoundEvent::Pause => audio.pause_line(),
        SoundEvent::Resume => audio.resume_line(),
        SoundEvent::StopAll => audio.stop_line(),
        SoundEvent::Sfx { .. } | SoundEvent::Bed { .. } => {}
    }
}

/// Turns the music down under the voices; what it returns gives the volume back to [`unduck`].
pub fn duck(audio: &mut AudioSystem) -> f32 {
    let before = audio.category_volume(Category::Music);
    audio.set_category_volume(
        Category::Music,
        before * BriefingLook::embedded().music_under_voices,
    );
    before
}

pub fn unduck(audio: &mut AudioSystem, before: f32) {
    audio.set_category_volume(Category::Music, before);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_cutscene::Action;

    fn assets() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    }

    #[test]
    fn the_shipped_briefings_load_and_every_file_they_name_is_there() {
        let c = sf_data::campaign::Campaign::embedded_f1();
        let scenes: Vec<&str> = c
            .missions
            .iter()
            .filter_map(|m| m.scene.as_deref())
            .collect();
        assert_eq!(
            scenes,
            [
                "assets/scenes/briefing/f1_m01.ron",
                "assets/scenes/briefing/f1_m02.ron"
            ]
        );
        for scene in scenes {
            let file = assets().join("..").join(scene);
            let b = Briefing::load(0, &file, &assets()).unwrap_or_else(|e| panic!("{scene}: {e}"));
            assert!(b.player.duration_ms() > 40_000, "{scene}");
        }
        assert!(Briefing::load(0, &assets().join("scenes/briefing/none.ron"), &assets()).is_err());
    }

    #[test]
    fn a_scene_that_names_a_missing_file_is_an_error() {
        let scene = assets().join("scenes/briefing/f1_m01.ron");
        // A root without any of the pictures and voices the scene names.
        let empty = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let why = Briefing::load(0, &scene, &empty).err().expect("an error");
        assert!(why.contains("of its files are missing"), "{why}");
    }

    #[test]
    fn the_fullscreen_chord_does_not_reach_the_briefing() {
        assert_eq!(heard_keys(true, vec![KeyCode::Enter]), []);
        assert_eq!(
            heard_keys(false, vec![KeyCode::Enter, KeyCode::KeyA]),
            [Key::Enter]
        );
    }

    #[test]
    fn the_shipped_keys_skip_pause_and_go_to_the_next_picture() {
        let look = BriefingLook::embedded();
        assert_eq!(look.music_under_voices, 0.25);
        assert_eq!(look.shot_times_ms, [6000, 21000, 44000]);
        let act = |code| key_of(code).and_then(|k| look.bindings.action(k));
        for code in [KeyCode::Escape, KeyCode::Space] {
            assert_eq!(act(code), Some(Action::SkipToEnd));
        }
        assert_eq!(look.bindings.action(Key::Click), Some(Action::SkipToEnd));
        assert_eq!(act(KeyCode::Enter), Some(Action::NextShot));
        assert_eq!(act(KeyCode::KeyP), Some(Action::TogglePause));
        assert_eq!(act(KeyCode::KeyA), None);
    }
}
