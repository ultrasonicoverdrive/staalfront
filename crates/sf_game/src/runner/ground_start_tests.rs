//! The start while the ground cannot be drawn yet, through the real runner (WP11.11v, docs/rules/menus.md "While the ground is
//! made"). There is no window here, so the renderer's answer (`GroundState`) is given by hand; what the renderer does with
//! its pipelines is `ground_start_gpu.rs` of sf_render.

use sf_render::GroundState;
use sf_sim::Tick;

use super::boot::{Sound, job};
use super::ground_start::{Step, behind_the_menu, opens_on_menu};
use super::quick_save_tests::click;
use super::save_tests::{runner, save_now, scratch, step_to};
use super::*;
use crate::menu::{Fit, Item, Screen};

const WAIT: Duration = Duration::from_secs(120);

/// A runner on `line` whose ground is still being made, under its start menu, with a sim that has its own clock.
fn waiting(line: &str) -> Runner {
    let mut o = Options::parse(
        crate::args::Preset::Game,
        line.split_whitespace().map(str::to_owned),
    );
    prepare_load(&mut o).expect("the options");
    let map = make_map(&o).expect("the map loads");
    let lod = sf_render::TerrainConfig::embedded().lod;
    let failed = Arc::new(AtomicBool::new(false));
    let mut r = Runner::new(o, map, lod, None, failed).expect("a runner");
    r.menu.open_start();
    r.note_ground(GroundState::Waiting);
    r
}

fn arrives(r: &mut Runner, state: GroundState) {
    r.note_ground(state);
    r.ground_was_seen();
}

/// The sim's clock does not run: time passes and no tick does.
fn stands_still(r: &Runner) -> bool {
    let before = r.sim.latest().tick();
    std::thread::sleep(Duration::from_millis(300));
    r.sim.latest().tick() == before
}

fn runs(r: &Runner) -> bool {
    let next = Tick(r.sim.latest().tick().0 + 1);
    r.sim.wait_for_tick(next, WAIT).is_some()
}

fn notice(r: &Runner) -> Option<(String, bool)> {
    let fit = Fit {
        rows: 12,
        columns: 2,
    };
    let notice = r.menu.model(fit)?.notice?;
    Some((notice.text, notice.warn))
}

#[test]
fn only_a_start_with_a_menu_goes_on_behind_it() {
    let behind = |line: &str, menu: bool| behind_the_menu(&runner(line).options, menu);
    assert!(behind("", true));
    assert!(behind("--exit-after 5 --menu start", true));
    for line in ["--match", "--sandbox", "--match --exit-after 5"] {
        assert!(!behind(line, false), "{line}");
    }
    assert!(behind("--match --loading-screen", false));
    // What is measured or pictured has everything before its first frame, whatever is open.
    for line in ["--shots out", "--bench", "--match --gpu-times"] {
        let line = format!("{line} --loading-screen");
        assert!(!behind(&line, true) && !behind(&line, false), "{line}");
    }
}

#[test]
fn every_step_is_taken_once_and_in_order() {
    let mut steps = vec![Step::Samples];
    while *steps.last().unwrap() < Step::Pipelines {
        let next = steps.last().unwrap().next();
        assert!(next > *steps.last().unwrap(), "{next:?}");
        steps.push(next);
    }
    assert_eq!(steps.len(), 11);
    // The order is the point: the models come up after the looks and before the scene that draws them.
    use Step as S;
    let order = [
        S::Samples,
        S::Icons,
        S::Ground,
        S::Marks,
        S::Occlusion,
        S::Haze,
        S::Bloom,
        S::Models,
        S::Pictures,
        S::Scene,
        S::Pipelines,
    ];
    assert_eq!(steps, order);
    // The bar of the loading screen: a part for each, all of them light only when the ground can be drawn.
    let done: Vec<u8> = steps.iter().map(|s| s.done()).collect();
    assert_eq!(done, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    assert_eq!((Step::Done.done(), Step::ALL), (11, 11));
    // Only the renderer's answer ends the start.
    assert_eq!(Step::Pipelines.next(), Step::Pipelines);
}

/// The menu answers while the ground is made, and a match started from it waits, unstepped, until the ground is there.
#[test]
fn a_match_started_before_its_ground_waits_behind_the_loading_screen() {
    let mut r = waiting("");
    assert!(r.hud.is_hidden(), "only the menu is drawn");
    click(&mut r, Item::OpenSettings);
    assert!(matches!(r.menu.screen(), Some(Screen::Settings(_))));
    click(&mut r, Item::Back);
    click(&mut r, Item::StartMatch);
    assert_eq!(r.menu.stack(), [Screen::Loading]);
    assert_eq!(notice(&r), Some(("Preparing the ground".into(), false)));
    assert_eq!(r.options.scene, Scene::Match, "the match is chosen");
    assert!(stands_still(&r));
    // Not there yet: nothing changes.
    arrives(&mut r, GroundState::Waiting);
    assert_eq!(r.menu.stack(), [Screen::Loading]);
    arrives(&mut r, GroundState::Ready);
    assert!(!r.menu.is_open() && !r.pristine && !r.hud.is_hidden());
    assert!(runs(&r));
}

/// Esc and Back give the game up; the start menu stays when the ground comes, and the same match can be started then.
#[test]
fn the_loading_screen_is_left_with_esc_or_back() {
    for leave in [Event::Escape, Event::Click(Item::MainMenu)] {
        let mut r = waiting("");
        click(&mut r, Item::StartMatch);
        let out = r.menu.handle(leave);
        assert_eq!(out, [Outcome::MainMenu]);
        r.apply_to_game(out);
        assert_eq!(r.menu.stack(), [Screen::Start]);
        arrives(&mut r, GroundState::Ready);
        assert_eq!(r.menu.stack(), [Screen::Start]);
        assert!(r.pristine && stands_still(&r));
        click(&mut r, Item::StartMatch);
        assert!(!r.menu.is_open());
        assert!(runs(&r));
    }
}

/// A start without a menu (`--match --loading-screen`) opens the loading screen by itself.
#[test]
fn a_game_that_starts_without_a_menu_waits_too() {
    let mut r = waiting("--match --loading-screen");
    r.menu.close_over_load();
    assert!(r.play());
    assert_eq!(r.menu.stack(), [Screen::Loading]);
    assert!(stands_still(&r));
    arrives(&mut r, GroundState::Ready);
    assert!(!r.menu.is_open());
    assert!(runs(&r));
}

#[test]
fn a_ground_that_never_comes_is_said_and_no_game_starts() {
    let broken = || GroundState::Failed("the driver".into());
    let words = Some(("The ground cannot be drawn".to_owned(), true));
    // While a game waits for it.
    let mut r = waiting("");
    click(&mut r, Item::StartMatch);
    arrives(&mut r, broken());
    assert_eq!(r.menu.stack(), [Screen::Start]);
    assert_eq!(notice(&r), words);
    assert!(r.failed.load(Ordering::Relaxed), "the exit code says it");
    assert!(stands_still(&r));
    // On the start menu, and at the next try.
    let mut r = waiting("");
    arrives(&mut r, broken());
    assert_eq!(notice(&r), words);
    click(&mut r, Item::OpenSettings);
    click(&mut r, Item::Back);
    click(&mut r, Item::StartSandbox);
    assert_eq!(r.menu.stack(), [Screen::Start]);
    assert_eq!(notice(&r), words);
    assert!(stands_still(&r));
}

/// A saved game waits as well, at the tick it was saved, and its load is refused when there will be no ground.
#[test]
fn a_loaded_game_waits_for_its_ground() {
    let dir = scratch("ground_load");
    let file = dir.join("a.sfsave");
    let mut a = runner("--match m1");
    step_to(&mut a, 60);
    save_now(&mut a, &file).expect("saved");
    drop(a);
    let mut r = waiting("");
    r.load(&file).expect("loads");
    r.close_menu_over_load();
    assert_eq!(r.menu.stack(), [Screen::Loading]);
    assert!(stands_still(&r) && !r.pristine);
    assert_eq!(r.sim.latest().tick(), Tick(60));
    arrives(&mut r, GroundState::Ready);
    assert!(!r.menu.is_open());
    assert!(runs(&r));

    let mut r = waiting("");
    arrives(&mut r, GroundState::Failed("the driver".into()));
    let why = r.load(&file).expect_err("no ground");
    assert_eq!(why, "The ground cannot be drawn");
    assert_eq!(r.menu.stack(), [Screen::Start]);
}

/// A scene that comes in while the set-up is under way is given to the renderer by the steps, from the ground on; after
/// them it is given at once.
#[test]
fn a_new_scene_sends_the_set_up_back_to_the_ground() {
    let mut r = waiting("");
    for (at, then, by_the_steps) in [
        (Step::Samples, Step::Samples, true),
        (Step::Ground, Step::Ground, true),
        (Step::Scene, Step::Ground, true),
        (Step::Pipelines, Step::Pipelines, false),
        (Step::Done, Step::Done, false),
    ] {
        r.start.step = at;
        // Never done: what counts is whether the start keeps it.
        r.start.ground = Some(job("t", || {
            loop {
                std::thread::park();
            }
        }));
        assert_eq!(r.start.takes_new_scene(), by_the_steps, "{at:?}");
        assert_eq!(r.start.step, then, "{at:?}");
        let kept = r.start.ground.is_some();
        assert_eq!(kept, !by_the_steps, "the ground of the scene before");
    }
}

/// However many maps are chosen while the ground is made, there is one pair of threads: the ground of the last choice
/// starts when the threads of the first are done.
#[test]
fn quick_choices_do_not_pile_up_threads() {
    let (go, gate) = std::sync::mpsc::channel::<()>();
    let mut start = super::ground_start::Start::done();
    start.step = Step::Ground;
    assert!(start.ground_may_start());
    start.ground = Some(job("t", move || {
        let _ = gate.recv_timeout(WAIT);
        panic!("of the scene that was left: nobody hears it")
    }));
    for _ in 0..3 {
        assert!(start.takes_new_scene());
        assert!(start.ground.is_none());
        assert!(!start.ground_may_start(), "the first pair is at work");
    }
    drop(go);
    let end = Instant::now() + WAIT;
    while !start.ground_may_start() {
        assert!(Instant::now() < end, "its end is not seen");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(start.left.is_none());
}

/// The runner gives the loading screen the step the start is at.
#[test]
fn the_loading_screen_shows_the_step_of_the_start() {
    let mut r = waiting("");
    click(&mut r, Item::StartMatch);
    for step in [Step::Samples, Step::Ground, Step::Pipelines] {
        r.start.step = step;
        r.show_progress();
        let fit = Fit {
            rows: 12,
            columns: 2,
        };
        let p = r.menu.model(fit).unwrap().progress.expect("a bar");
        assert_eq!((p.done, p.of), (step.done(), 11));
    }
}

/// Whether the window may open first is known from the options alone, before there is a runner: they must agree.
#[test]
fn the_options_say_whether_the_game_opens_on_its_menu() {
    for (line, menu) in [
        ("", true),
        ("--menu start --exit-after 5", true),
        ("--match", false),
        ("--sandbox", false),
        ("--bench", false),
        ("--crowd", false),
        // A scene without menus, whatever is asked.
        ("--crowd --menu start", false),
    ] {
        let r = runner(line);
        assert_eq!(r.menu.is_open(), menu, "{line}");
        assert_eq!(opens_on_menu(&r.options), menu, "{line}");
    }
}

/// The sound comes when it is there, and nobody waits for it on the menu. A volume the player set meanwhile is the one it
/// plays with; the numbers of the file are known to the sound page.
#[test]
fn the_sound_comes_later_and_takes_what_the_player_chose_meanwhile() {
    let mut r = waiting("");
    let saved = r.menu.settings().sound.clone();
    let mut chosen = r.menu.settings().clone();
    chosen.sound.music = Some(7);
    let (go, gate) = std::sync::mpsc::channel::<()>();
    r.start.sound = Some(job("t", move || {
        // With a limit: a game that waits for the sound fails here, and does not hang.
        let _ = gate.recv_timeout(std::time::Duration::from_secs(20));
        let root = sf_engine::AssetRoot::resolve().root().to_path_buf();
        let mut audio = sf_audio::AudioSystem::silent(&root);
        let (fx, warning, base) =
            crate::fx_sound::start_audio_with(&root, None, &saved, &mut audio);
        Sound {
            audio,
            fx,
            warning,
            base,
            saved,
        }
    }));
    r.take_sound(false);
    assert!(r.audio.is_none() && r.start.sound.is_some());
    r.menu.set_settings(chosen);
    go.send(()).unwrap();
    r.take_sound(true);
    assert!(r.start.sound.is_none());
    let now = r.menu.sound_now().mix;
    let audio = r.audio.as_ref().expect("the sound is there");
    let shipped = crate::settings::SoundBase::from_config(&AudioConfig::embedded());
    assert_ne!(now.music, shipped.music);
    assert_eq!(audio.category_volume(sf_audio::Category::Music), now.music);
    assert_eq!(audio.master_volume(), now.master);
}

/// The step `Models` uploads the set, a part a frame: with no budget one mesh each, and the start stays at the step until
/// all of it is there.
#[test]
fn the_models_step_uploads_the_set_over_frames() {
    let mut r = runner("--match m1");
    let renderer = sf_render::Renderer::headless(64, 64, &sf_render::GpuOptions::software())
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.renderer = Some(renderer);
    let meshes = r.instancer.models().extra_meshes().len();
    assert!(meshes > 1);
    assert_eq!(r.start.model_budget, Duration::from_millis(12));
    r.start.model_budget = Duration::ZERO;
    r.start.step = Step::Models;
    let root = sf_engine::AssetRoot::resolve().root().to_path_buf();
    for frame in 1..meshes {
        r.go_on_starting(&root);
        assert_eq!(r.start.step, Step::Models, "frame {frame} of {meshes}");
    }
    r.go_on_starting(&root);
    assert_eq!(r.start.step, Step::Pictures);
    // Nothing is left to do: an upload of no budget says the set is there.
    let renderer = r.renderer.as_mut().expect("renderer");
    assert!(renderer.upload_models_step(&r.instancer, Duration::ZERO));
}
