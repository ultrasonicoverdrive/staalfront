//! The game shell: glues all crates together. Library of the two binaries
//! `sf_game` (the development viewer) and `sf_demo` (the engine demo and
//! benchmark of milestone M0, `tools/sf_demo`).
//!
//! # Why one library and two binaries (WP1.14)
//!
//! `sf_demo` is a separate binary because PLAN.md and the README name it
//! (`cargo run --release -p sf_demo -- --bench`) and because it is a *fixed*
//! thing: the thing M0 was measured with. `sf_game` will become the real game
//! (phase 2 on: data-driven units, orders, the actual UI) and will stop being
//! a demo. Both need the same window loop, camera, HUD, F1 panels and
//! renderer glue, so that code lives here once and a binary only picks the
//! defaults ([`Preset`]): `sf_game` starts in the sandbox (below), `sf_demo` shows
//! 5,000 wandering units with the test pack's glTF models mixed in and has
//! `--bench`. Nothing is duplicated, and the day `sf_game` grows beyond the demo the shared part
//! can be split off without touching `sf_demo`.
//!
//! # What the window shows
//!
//! Opens the window (sf_engine), draws the sf_render world scene through the
//! game camera every frame and prints the sim tick and frame rates once per
//! second. Camera controls come from `assets/config/input.ron`: wheel = zoom
//! toward the cursor, WASD/arrows/screen edge = pan, middle mouse drag = grab
//! the ground.
//!
//! **Scale (B12).** The sim counts 4 m cells; the map handed to the sim is
//! `Map::size_in_cells()` of a terrain with four 1 m samples per cell side.
//! The camera, the instancer, the minimap and the sound listener work in
//! metres, and cells become metres only through the helpers of
//! `sf_math::render_bridge` (`sf_math::CELL_METRES`): the units in
//! `Motion::from_fixed` and the minimap dots in `hud.rs` both use
//! `vec2_cells_to_metres`. The default map is 256 x 256 cells = 1,024 m
//! (`--map-cells n` for a smaller one, `--map <dir>` for a map directory).
//!
//! **Sandbox (WP3.2).** `sf_game` starts with a few units and structures of each
//! side, spawned from the unit definitions (`assets/config/unit_defs.ron`)
//! through the command queue ([`sandbox`]); each role is drawn with the model
//! or placeholder shape and the strategic icon its definition names, structures
//! at their footprint of 4 m cells ([`roster`], [`looks`]); the F1 panel names the
//! hovered unit and shows its hit points and its order. Units are selected (WP3.3,
//! [`selection`]): click, drag a rectangle, shift to add or toggle, double-click for the
//! same kind in view, control + 1-9 to assign a group, 1-9 to recall it (twice to centre
//! the camera), a click on an enemy to inspect it; the feedback is in [`selection_view`].
//! Selected units take orders (WP3.4, [`commands`]): right-click moves, shift-right-click
//! queues, C stops, X scatters, H holds position (all rebindable actions of
//! `assets/config/input.ron`). The cursor shows what a click will do (WP3.5,
//! [`cursor`]): right-click gives exactly the order of the cursor, so it moves on the
//! ground, attacks an enemy, guards one of your own, attack-moves with F held, and does
//! nothing where the units cannot go.
//! `--crowd` brings back the old scene of 2,000 placeholder wanderers, `--units
//! N` adds N of them to the sandbox, `--models none` draws the roles as shapes.
//! `sf_demo` is always the crowd (it is what the M0 benchmark was measured on).
//!
//! **The sidebar (WP11.1).** The sandbox has a column on the right edge with the credits, the
//! power-bar hook, four build tabs and a grid of items: a click on a structure starts the build
//! mode, a click on a unit queues it at the primary factory, a right-click cancels
//! ([`sidebar`] decides what a tab shows and what a click does, [`sidebar_layout`] where
//! things are, [`sidebar_view`] draws it; `docs/rules/sidebar.md`).
//!
//! **Units (WP1.6).** An `sf_sim` world with `--units N` wanderers is stepped
//! at 20 Hz and drawn instanced on top of the terrain, positions interpolated
//! between the last two ticks, tile-culled against the camera frustum.
//!
//! **The simulation has a thread of its own (WP1.15).** The world is stepped by
//! [`sim_thread`] with its own 20 Hz clock; the main thread sends it commands
//! and draws from the [`sim_snapshot::SimSnapshot`] it publishes after each
//! tick, so a slow tick (13 to 22 ms for 2,000 colliding units) never stalls a
//! frame. If the sim cannot keep its clock the F1 panel says "sim behind" and
//! the frames carry on (`--sim-delay-ms N` shows it). `docs/architecture.md`
//! section 18 has the thread model. The sim is 2D; the
//! height a unit stands on is looked up in the terrain for display only. Three
//! placeholder shapes (cube, cylinder, cone) in four player colors; with
//! `--models testpack` the glTF vehicles of the test pack join them and its
//! buildings stand still in a base at the centre of the map
//! ([`population`]). `--exit-after <s>` prints a frame-time and instancing
//! summary on exit.
//!
//! **F1** toggles the egui debug panels (WP1.11, [`debug_ui`]): frame time
//! graph, draw calls and instances, live camera tunables, sim tick and
//! checksum, LOD colouring and the 4 m cell grid. `--debug-ui` starts with
//! them open. While hidden they cost nothing. In debug builds
//! `assets/config/units.ron` is hot-reloaded like the input and audio RON.
//!
//! **HUD (WP1.12, WP11.17i).** `sf_ui` draws the build deck bottom right, the minimap
//! block bottom left (its strip has the button that toggles the unit dots), the selection
//! slot, the credits and power plate and the notice strip ([`hud`], [`hud_layout`]); fps,
//! units and tick are in the F1 panel. The UI sees
//! the mouse first: a press or wheel over it never reaches the camera. A
//! click on the terrain plays a sound where it lands.
//!
//! **Model LOD, strategic icons and hover (WP1.9).** Each model has a chain of
//! meshes chosen per unit by projected size (`assets/config/units.ron`); the
//! models are drawn at every zoom, with screen-fixed icons in player colour
//! over them in the farthest zoom band (`assets/config/camera.ron`). The unit under the cursor is
//! picked, highlighted and named in the F1 panel. `--hover x,y` fixes the
//! cursor for screenshots, `--unit-display auto|models|icons` forces the
//! display.
//!
//! **Terrain (WP1.7, WP1.8).** The ground is the engine terrain with levels
//! of detail and culling (`assets/config/terrain.ron`; `--lod-px`,
//! `--lod-level`, `--debug-lod`), and the camera works against the real
//! terrain.
//!
//! # Benchmark and smoke test
//!
//! `--bench` flies a fixed camera path ([`bench`]) in real fullscreen at
//! 1920 x 1080 without vsync and writes `bench.json`; `--shots <dir>` writes
//! three screenshots (close-up, middle, whole map) and exits. Both are what
//! CI runs on the software adapters. See the README, "Benchmark (M0)".

pub mod ai_level;
pub mod alerts;
pub mod anim_book;
pub mod announce;
pub mod args;
pub mod bench;
pub mod bench_scene;
pub mod bridge_view;
pub mod briefing;
pub mod build_mode;
pub mod campaign_list;
pub mod campaign_progress;
pub mod cargo_view;
pub mod cell_overlay;
pub mod collapse;
pub mod command_bar;
pub mod command_view;
pub mod commands;
pub mod construction_view;
pub mod cursor;
pub mod debug_gizmos;
pub mod debug_ui;
pub mod decal_feed;
pub mod fog_view;
pub mod fx;
pub mod fx_events;
pub mod fx_load;
pub mod fx_sound;
pub mod gear_book;
pub mod grade_state;
pub mod ground_dress;
pub mod hitch;
pub mod hud;
pub mod hud_layout;
pub mod hud_material;
pub mod hud_motion;
pub mod hud_mounts;
pub mod light_state;
pub mod look_reload;
pub mod looks;
pub mod map_list;
pub mod match_view;
pub mod matchplay;
pub mod menu;
pub mod menu_look;
pub mod menu_view;
pub mod mission_notes;
pub mod mission_roster;
pub mod money_view;
pub mod objectives;
pub mod ore_view;
pub mod palette;
pub mod placement_view;
pub mod playfield;
pub mod population;
pub mod production_view;
pub mod prop_events;
pub mod prop_fx;
pub mod prop_looks;
pub mod prop_view;
pub mod quick_save;
pub mod radar_look;
pub mod rally;
pub mod recoil;
pub mod record;
pub mod repair_mode;
pub mod repair_view;
pub mod roster;
pub mod runner;
pub mod sandbox;
pub mod save_host;
pub mod selection;
pub mod selection_panel;
pub mod selection_panel_view;
pub mod selection_view;
pub mod settings;
pub mod sidebar;
pub mod sidebar_layout;
pub mod sidebar_pictures;
pub mod sidebar_view;
pub mod sim_snapshot;
pub mod sim_thread;
pub mod skirmish;
mod sound_browser;
pub mod storage_view;
pub mod tree_fire;
pub mod unit_voice;
pub mod vehicle_trial;
pub mod vision_view;
pub mod wear_feed;
pub mod woods;
pub mod wreck_looks;
pub mod wreck_pose;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use sf_engine::EngineConfig;
use sf_render::{StartLap, TerrainConfig};

pub use args::{Options, Preset};

/// The exit code of a run that refuses its AI level (WP9.4c): a bad `--ai`, or a shipped level whose
/// profile file is missing.
pub const AI_REFUSED_EXIT: i32 = 2;

/// Why the game will not start with these options and these assets because of the AI levels, `None` when
/// it can: the refused `--ai` first, then a level of `ai_levels.ron` with no `ai/<level>.ron` under
/// `assets`. [`run`] says it and returns [`AI_REFUSED_EXIT`] before it makes a window.
pub fn ai_refusal(options: &Options, assets: &std::path::Path) -> Option<String> {
    if let Some(refused) = &options.ai_refused {
        return Some(refused.clone());
    }
    ai_level::AiLevels::embedded().check_profiles(assets).err()
}

/// Run the game window with the options of this process's command line.
/// Returns the process exit code: 0 after a normal run, 1 when the options,
/// the map or the model pack are unusable, the renderer could not start, a
/// frame failed or a requested file could not be written.
pub fn run(preset: Preset) -> i32 {
    sf_render::mark_start();
    let name = match preset {
        Preset::Game => "sf_game",
        Preset::Demo => "sf_demo",
    };
    let lap = StartLap::new("options, settings and models");
    let mut options = Options::from_env(preset);
    for warning in &options.warnings {
        eprintln!("{name}: {warning}");
    }
    // `--ai` with something the game will not start with, or a level without its profile (WP9.4c):
    // said once, nothing starts.
    if let Some(refused) = ai_refusal(&options, sf_engine::AssetRoot::resolve().root()) {
        eprintln!("{name}: {refused}");
        return AI_REFUSED_EXIT;
    }
    // The player's settings (WP11.5a): read before the window is made, because the window mode, the
    // frame cap and the present mode depend on them. A bad file is said once and replaced by the
    // defaults.
    let settings_path = settings::path_for(&options, settings::Os::current(), &|n| {
        std::env::var(n).ok()
    });
    // The overrides are checked against the `input.ron` the game runs with, not the built-in one.
    let shipped = sf_engine::Bindings::load(
        &sf_engine::AssetRoot::resolve()
            .root()
            .join("config/input.ron"),
    )
    .unwrap_or_else(|_| sf_engine::Bindings::builtin());
    let loaded = settings_path
        .as_deref()
        .map(|p| settings::load_from(p, &shipped))
        .unwrap_or_else(|| settings::Loaded {
            settings: settings::Settings::default(),
            warnings: Vec::new(),
        });
    for warning in &loaded.warnings {
        eprintln!("{name}: {warning}");
    }
    let start = settings::startup(&options, &loaded.settings);
    options.screen = start.screen;
    options.present = start.present;
    options.frame_cap = start.frame_cap;
    let pack = match &options.models {
        Some(pack) => match runner::load_pack(pack) {
            Ok(pack) => Some(pack),
            Err(e) => {
                eprintln!("{name}: --models {pack}: {e}");
                return 1;
            }
        },
        None => None,
    };
    // `--load FILE` (WP13.1e-3): the match and the AI level come from the file; refused before any window.
    if let Some(refused) = &options.load_refused {
        eprintln!("{name}: {refused}");
        return 1;
    }
    if let Err(e) = runner::prepare_load(&mut options) {
        eprintln!("{name}: {e}");
        return 1;
    }
    // `--replay FILE` (WP13.2a): a save file gives the match and AI level too.
    if let Err(e) = runner::prepare_replay(&mut options) {
        eprintln!("{name}: {e}");
        return 1;
    }
    drop(lap);
    let mut lod = TerrainConfig::embedded().lod;
    if let Some(px) = options.lod_px {
        lod.error_px = px;
    }
    lod.force_level = options.lod_level;

    let config = EngineConfig {
        title: format!("Staalfront ({name})"),
        frame_cap_hz: options.frame_cap,
        screen_mode: options.screen,
        hot_reload: look_reload::watch_allowed(options.shots.is_some(), options.bench.is_some()),
        ..EngineConfig::default()
    };
    let failed = Arc::new(AtomicBool::new(false));
    let opens_on_menu = runner::ground_start::opens_on_menu(&options);
    let behind = runner::ground_start::behind_the_menu(&options, opens_on_menu);
    let (window_options, saved_sound) = (options.clone(), loaded.settings.sound.clone());
    let scene = {
        let failed = failed.clone();
        move || {
            let map = runner::make_map(&options)?;
            let mut app = runner::Runner::new(options, map, lod, pack, failed)?;
            app.set_settings(loaded.settings, settings::Store::new(settings_path));
            Ok(app)
        }
    };
    let ran = if behind {
        // The window first, the scene and the sound behind it (WP11.11v).
        let boot =
            runner::boot::Boot::new(name, window_options, saved_sound, failed.clone(), scene);
        sf_engine::run(config, boot)
    } else {
        match scene() {
            Ok(app) => sf_engine::run(config, app),
            Err(e) => {
                eprintln!("{name}: {e}");
                return 1;
            }
        }
    };
    if let Err(e) = ran {
        eprintln!("{name}: {e}");
        return 1;
    }
    i32::from(failed.load(Ordering::Relaxed))
}

/// Test support (zoom fix round 4): the factor `motion` is drawn at on a `map_m` metre map at the farthest
/// zoom with the shipped bands, as `Runner::build_units` passes them (unit and structure scale), measured
/// as its drawn box (`Instancer::visit_drawn`) against the same frame at scale 1, rounded to 0.01.
#[cfg(test)]
pub(crate) fn drawn_scale_at_zoom_one(
    style: &sf_render::Style,
    motion: sf_render::Motion,
    map_m: f32,
) -> f32 {
    use sf_render::model::EyeView;
    use sf_render::{Blend, Camera, CameraConfig, FrameView, Frustum, Instancer};
    let bands = sf_render::CameraSettings::embedded().zoom;
    let mut cam = Camera::new(
        CameraConfig {
            map_size: sf_render::camera::DVec2::new(f64::from(map_m), f64::from(map_m)),
            ..CameraConfig::default()
        },
        960,
        720,
    );
    cam.set_zoom(1.0);
    let vp = cam.view_proj();
    let frustum = Frustum::from_view_proj(vp);
    let eye = EyeView::from_view_proj(vp, 720.0);
    let mut inst = Instancer::new(style.clone(), (map_m, map_m));
    inst.update_tick([motion]);
    let mut size = |view: FrameView| {
        inst.build_frame(&view, |_, _| 0.0);
        let mut x = None;
        inst.visit_drawn(|_| true, |d| x = Some(d.size[0]));
        x.expect("the motion is drawn")
    };
    let true_size = size(FrameView::new(&frustum, 0.0, eye, Blend::MODELS, 1.0));
    let drawn = size(
        FrameView::new(&frustum, 0.0, eye, bands.blend(1.0), 1.0)
            .with_model_scale(bands.model_scale(1.0))
            .with_structure_scale(bands.structure_scale(1.0)),
    );
    (drawn / true_size * 100.0).round() / 100.0
}

#[cfg(test)]
mod ai_refusal_tests {
    use super::*;

    fn options(line: &str) -> Options {
        Options::parse(Preset::Game, line.split_whitespace().map(str::to_owned))
    }

    /// WP9.4c: a bad `--ai` and a level without its profile stop the game before a window, with exit 2;
    /// a good level with the shipped assets starts.
    #[test]
    fn a_refused_ai_level_stops_the_run_with_exit_code_two() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        assert_eq!(AI_REFUSED_EXIT, 2);
        assert_eq!(
            ai_refusal(&options("--match m1_ai --ai hard"), &assets),
            None
        );
        assert_eq!(ai_refusal(&options(""), &assets), None);
        let bad = ai_refusal(&options("--match m1_ai --ai brutal"), &assets).expect("refused");
        assert!(bad.contains("easy, normal, hard, unfair"), "{bad}");
        let empty = std::env::temp_dir().join(format!("sf_no_ai_{}", std::process::id()));
        std::fs::create_dir_all(&empty).unwrap();
        let missing = ai_refusal(&options(""), &empty).expect("refused");
        assert!(missing.contains("easy.ron"), "{missing}");
        std::fs::remove_dir_all(&empty).ok();
    }
}
