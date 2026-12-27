//! Command line of `sf_game` and `sf_demo`.
//!
//! One parser for both binaries; they differ only in the [`Preset`] whose
//! defaults apply. Unknown flags are ignored (the old behaviour), a flag whose
//! value does not parse falls back to the default with a note on stderr.

use std::path::PathBuf;
use std::time::Duration;

use sf_engine::ScreenMode;
use sf_render::Present;

use crate::debug_ui::UnitDisplay;

/// What the world starts with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    /// A crowd of wandering placeholder entities (the engine demo and its
    /// benchmark, and `sf_game --crowd`): kinds are opaque numbers that
    /// [`crate::population`] maps to shapes.
    Crowd,
    /// The sandbox (WP3.2): a few units and structures of each side from the
    /// unit definitions, spawned on the playfield ([`crate::sandbox`]).
    Sandbox,
    /// The first match (WP7.6): the sandbox's controls on the map and with the starting objects of a
    /// match file, against a static opponent, with a victory or a defeat ([`crate::matchplay`]).
    Match,
}

/// Which binary is running: sets the defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    /// `sf_game`: the development viewer, the sandbox.
    Game,
    /// `sf_demo`: the engine demo of milestone M0, 5,000 units, the test
    /// pack's models in the mix, benchmark mode.
    Demo,
}

/// Placeholder units of the dev viewer's `--crowd` scene.
pub const GAME_UNITS: u32 = 2000;
/// Units of the engine demo (PLAN.md WP1.14).
pub const DEMO_UNITS: u32 = 5000;
/// The demo's map side in gameplay cells (1,024 m at 4 m per cell, B12).
pub const DEFAULT_MAP_CELLS: u32 = 256;
/// The model pack of the demo (`assets/config/models.ron`).
pub const DEMO_PACK: &str = "testpack";
/// Length of the benchmark flight in seconds.
pub const DEFAULT_BENCH_SECONDS: f64 = 75.0;
/// Samples a pixel of the scene pass when `--msaa` is not given (WP11.11d); see `docs/rules/msaa.md`
/// for the measurement behind it. A start-up default of a setting, like `--shadows`, not a look.
pub const DEFAULT_MSAA: u32 = 4;
/// The reference resolution of the benchmark (PLAN.md B10).
pub const BENCH_RESOLUTION: (u32, u32) = (1920, 1080);

/// `--bench`: the scripted camera flight with frame-time measurement.
#[derive(Clone, Debug, PartialEq)]
pub struct BenchOptions {
    /// Length of the flight in seconds (time based unless `frames` is set).
    pub seconds: f64,
    /// Fly the whole path in exactly this many frames instead of this many
    /// seconds (CI smoke test, `--frames 300`).
    pub frames: Option<u32>,
    /// Where the JSON goes.
    pub out: PathBuf,
}

/// Everything the command line decides.
#[derive(Clone, Debug)]
pub struct Options {
    pub preset: Preset,
    /// What the world starts with.
    pub scene: Scene,
    /// Placeholder wanderers: the crowd of the crowd scene, extra ones on top
    /// of the sandbox (none by default).
    pub units: u32,
    /// Whether a world without fog shows the development landmarks (`sf_render::scene::world_markers`: a grid of
    /// coloured pillars and a few blocks). Not in a session that opens on the start menu, so nothing chosen there
    /// shows them; every run that names its scene keeps them.
    pub landmarks: bool,
    /// Model pack name for the crowd scene, `None` = placeholder shapes only.
    pub models: Option<String>,
    /// Draw the roles of the unit definitions with their glTF models
    /// (sandbox scene); false (`--models none`) = placeholder shapes only.
    pub role_models: bool,
    /// Map directory; `None` = generate a `map_cells` square map.
    pub map_dir: Option<String>,
    pub map_cells: u32,
    pub exit_after: Option<Duration>,
    pub auto_zoom: bool,
    pub panels: bool,
    /// `--no-hud` (WP11.17i part two): the game's HUD is not built or drawn (the deck, the minimap block,
    /// the selection slot, the clusters, the notice strip, the result banner); the menu still is. For clean
    /// pictures and screenshots. The world's own bars and rings are not the HUD and stay.
    pub no_hud: bool,
    /// `--loading-screen` (WP11.11v): a start without a menu waits for the ground behind the loading screen too, as a game
    /// started from the menu does, instead of before the first frame. For looking at it and measuring it.
    pub loading_screen: bool,
    pub grid: bool,
    /// `--debug-fog` (WP8.1): the world gets vision rules and the debug view of shroud and fog is on
    /// (the checkbox of the F1 panel does the same later). Debug only: it is not a fair view.
    pub fog: bool,
    pub lod_tint: bool,
    pub hover: Option<(f32, f32)>,
    /// `--build <role>`: start with this structure chosen to build, as if B had been pressed
    /// until it came up (WP6.2). Sandbox only; a role the local faction does not build is reported.
    pub build: Option<String>,
    /// `--build-at x,y`: the ghost sits on this cell whatever the cursor does (screenshots).
    pub build_at: Option<(u32, u32)>,
    pub unit_display: UnitDisplay,
    pub zoom: Option<f64>,
    pub focus: Option<(f64, f64)>,
    pub frame_cap: Option<u32>,
    pub lod_px: Option<f32>,
    pub lod_level: Option<u8>,
    pub ra_audio: Option<String>,
    pub bench: Option<BenchOptions>,
    /// `--shots <dir>`: write three screenshots (close-up, middle, whole map)
    /// into `dir` and exit (CI smoke test).
    pub shots: Option<PathBuf>,
    /// `--shots-tick N`: the screenshots of `--shots` begin only once the simulation has reached tick N
    /// (so that a fight started with `--fight` has happened); 0 = at once.
    pub shots_tick: u64,
    /// `--briefing ID`: start that campaign mission (`F1-M01`) with its briefing at once; with `--shots` the
    /// pictures of the briefing are written and the game exits.
    pub briefing: Option<String>,
    /// `--shots-zooms 0.1,0.45,1`: take the screenshots of `--shots` at these camera zooms (0 = closest,
    /// 1 = farthest) instead of the three standard ones; the files are named `zoom_<z>.png`.
    pub shots_zooms: Option<Vec<f64>>,
    /// `--grade NAME`: start with this preset of `grade_look.ron` instead of its `active` one (the
    /// screenshots of each look, WP11.11a).
    pub grade: Option<String>,
    /// `--light NAME`: start with this preset of `light_look.ron` instead of the one the match file
    /// names or the file's `active` one (WP11.11b). The grade follows the light unless `--grade` names one.
    pub light: Option<String>,
    /// `--shadows on|off`: the sun shadow map (WP11.11c); on unless `off` is given. The F1 panel
    /// switches it too.
    pub shadows: bool,
    /// `--msaa 1|4`: samples a pixel of the scene pass (WP11.11d): 1 is off. The F1 panel switches it
    /// too; an adapter that cannot do 4 stays at 1.
    pub msaa: u32,
    /// `--surface on|off`: the surface shading of models that have a detail image (WP11.11h), on
    /// unless `off` is given; off also keeps the images out of video memory (`surface_look.ron`).
    pub surface: bool,
    /// `--ao on|off`: the screen-space ambient occlusion (WP11.11i), on unless `off` is given (`ao_look.ron`,
    /// `enabled`, is the switch of the file); off draws the picture of before, bit for bit.
    pub ao: bool,
    /// `--dress on|off` (WP11.20d-2): the rock outcrops ([`crate::ground_dress`]).
    pub dress: bool,
    /// `--ao-debug`: draw the occlusion alone, as grey, instead of blending it into the picture (looking, tuning).
    pub ao_debug: bool,
    /// `--haze on|off`: the distance haze (WP11.11k), on unless `off` is given (`haze_look.ron`, `enabled`, is the
    /// switch of the file); off draws the picture of before, bit for bit.
    pub haze: bool,
    /// `--bloom on|off`: the bloom round glowing things (WP11.11l), on unless `off` is given (`bloom_look.ron`,
    /// `enabled`, is the switch of the file); off draws the picture of before, bit for bit.
    pub bloom: bool,
    /// `--dust on|off`: the dust behind moving vehicles (WP11.11p), on unless `off` is given (`effects.ron`,
    /// `dust.enabled`, is the switch of the file); off draws the picture of before, bit for bit.
    pub dust: bool,
    /// `--dust-crowd` (a benchmark switch): the placeholder units of the crowd scene throw dust as tracked vehicles
    /// do, so `--bench` measures the dust with thousands of moving units.
    pub dust_crowd: bool,
    /// `--gear on|off`: the running gear of vehicles whose models carry gear data (WP11.11o), on
    /// unless `off` is given (`vehicle_look.ron`, `gear.enabled`, is the switch of the file).
    pub gear: bool,
    /// `--decals on|off`: the ground decals (WP11.11e), on unless `off` is given.
    pub decals: bool,
    /// `--decals-full` (a benchmark switch): lays the whole track ring at the start and keeps it for an
    /// hour, so that `--bench` measures the full buffer.
    pub decals_full: bool,
    /// `--smoke on|off`: the soft, lit smoke (WP11.11f), on unless `off` is given; off draws the smoke-class
    /// particles as the flat discs of before.
    pub smoke: bool,
    /// `--smoke-full` (a benchmark switch): fills the particle pool with smoke in a block round the middle of
    /// the map at the start and keeps it for an hour, so that `--bench` measures a full smoke load.
    pub smoke_full: bool,
    /// `--fx-full` (a benchmark switch): half a screen of effect sprites and their lights in every frame, so that
    /// `--bench` measures a full load of them (WP11.11q1b, `crate::fx_load`).
    pub fx_full: bool,
    /// `--sprites on|off`: the animated sprites and the lights of the fight (WP11.11q1c), on unless `off` is given; off
    /// draws the puffs and discs of before, bit for bit.
    pub sprites: bool,
    /// `--fight` (sandbox scene): at the start every armed mobile unit of each side is sent on attack-move
    /// to the other side's base, so the sandbox fights without anyone giving an order (WP5.5): to see
    /// shots, deaths, wrecks and rubble in the viewer. Without it the sides stand still, out of reach.
    /// In the crowd scene (`sf_demo`, `sf_game --crowd`) it adds the armed skirmish of the combat benchmark
    /// of M0c, waves of units at three sites over the same crowd (WP5.6b, `crate::skirmish`).
    pub fight: bool,
    /// `--harvest` (sandbox scene): the world is given the harvest rules (WP7.2) and, besides what the
    /// sandbox places, Meridian gets a refinery and three harvesters beside the ore field nearest the
    /// middle of the map, so that the loop can be watched: mining, driving back, queueing, unloading.
    /// Without it the sandbox has no harvest rules and its harvesters stand where they are put.
    pub harvest: bool,
    /// `--anim-trial` (WP11.7e-2, dev look entry): the role named by `trial` in
    /// `assets/config/anim_look.ron` is drawn with the skinned model of `trial.model` (the generated
    /// MakeHuman rifleman since WP11.7f-0), whose clips idle, walk, fire and die follow what its units do. Presentation only;
    /// off, that role has the model of `unit_defs.ron` (the riflemen of set v6 have clips of their own, WP11.13c).
    pub anim_trial: bool,
    /// `--terrain-photo` (WP11.10-0, dev switch): the terrain types that `assets/config/terrain_photo.ron`
    /// names (grass, road, rock, bridge and the four ore fill levels since WP11.10a) are drawn from the
    /// photo tiles. Presentation only; off, the terrain is drawn as it was.
    pub terrain_photo: bool,
    /// `--splat on|off` (WP11.11j1): grass-family splat tiles, height blend, normal mapping and
    /// specular shading, on unless `off` is given or `terrain_look.ron` `splat.enabled` is false.
    /// Mutually exclusive with `--terrain-photo` (photo wins).
    pub splat: bool,
    /// `--tufts on|off` (WP11.11j2): the grass tufts on the splatted ground, on unless `off` is given or
    /// `terrain_look.ron` `tufts.enabled` is false. Without the splat there are none.
    pub tufts: bool,
    /// `--water on|off` (WP11.19a): the moving water, on unless `off` is given or `terrain_look.ron`
    /// `water.enabled` is false. Without the splat the water is the flat look.
    pub water: bool,
    /// `--vehicle-trial` (WP11.8-0, dev look entry): the role named by `assets/config/vehicle_trial.ron`
    /// (the heavy tank) is drawn with the Blender-made model of `assets/source/vehicles/`. Presentation
    /// only; off, every role looks as it did.
    pub vehicle_trial: bool,
    /// `--gear-trial` (WP11.11o, dev look entry): the roles of `assets/config/gear_trial.ron` are drawn with
    /// the test models of `assets/testpack_gear/` that carry running-gear data. Presentation only; off, every
    /// role looks as it did.
    pub gear_trial: bool,
    /// `--match [FILE]` (WP7.6): play the match of `FILE` (`assets/matches/m1.ron` when no file follows):
    /// its map, its players, their credits and starting objects, against a static opponent or, since WP9.1d,
    /// the computer opponent the file gives a player (`FILE` may be a bare name: `m1_ai` is
    /// `assets/matches/m1_ai.ron`). Sets the scene to [`Scene::Match`]. `Some(None)` is the default match; `None` is no match.
    pub match_file: Option<Option<PathBuf>>,
    /// `--ai LEVEL` (WP9.4c, only with `--match`): every computer player of the match plays this shipped
    /// profile (`assets/config/ai_levels.ron`: easy, normal, hard, unfair) instead of the one the match file names.
    /// Only ever a shipped level: a bad one is in [`Options::ai_refused`] instead.
    pub ai_level: Option<String>,
    /// `--ai` was given something the game will not start with (no `--match`, no value, or a level that is
    /// not shipped): the message. `sf_game::run` prints it and ends without starting.
    pub ai_refused: Option<String>,
    pub screen: ScreenMode,
    pub present: Present,
    /// `--windowed`, `--fullscreen` or `--resolution` was given: the window mode of the command line
    /// wins over the player's settings (WP11.5a).
    pub screen_given: bool,
    /// `--present` was given: it wins over the vsync setting.
    pub present_given: bool,
    /// The game starts with the start menu (WP11.5a): `sf_game` with no flag that chooses or tunes a scene
    /// and no `--bench`, `--shots` or `--exit-after`, so scripts and benchmarks that name what they run
    /// do not meet a menu. `--menu start` asks for it.
    pub menu: bool,
    /// `--menu NAME` (WP11.5a): open this menu at the start, or for `pause` and the settings pages once
    /// `--shots-tick` is reached (screenshots). The pause menu and the settings lie over the scene.
    pub open_menu: Option<crate::menu::Preset>,
    /// Allocate the unit instance buffers at their largest size at load
    /// (the fix of follow-up 14); `--no-reserve` turns it off to reproduce
    /// the hitches.
    pub reserve: bool,
    /// `--sim-delay-ms N`: every sim tick takes N ms longer, as a heavy one
    /// would (WP1.15): to see the sim fall behind (the F1 panel says so) while
    /// the frames stay smooth. Zero = off.
    pub sim_delay: Duration,
    /// `--record FILE` (WP1.16a, only with `--match`): write every command the player gave, with the tick it
    /// ran at, to `FILE` when the game ends, as an `sf_headless` scenario (`docs/rules/hitch_log.md`).
    pub record: Option<PathBuf>,
    /// `--hitch-log FILE` (WP1.16a): write the hitch log (every frame over 50 ms with its parts, the
    /// totals, the slow sim ticks) to `FILE` as JSON when the game ends.
    pub hitch_log: Option<PathBuf>,
    /// `--gpu-times` (WP11.14g): the exit summary also gives the GPU time of the frames, in every scene but the
    /// benchmark (which reports its own): what a place on a map costs, with `--focus`, `--zoom` and `--exit-after`.
    pub gpu_times: bool,
    /// `--reveal` (WP11.20w-1, only with `--shots` or `--gpu-times`): the picture shows the whole map, as a replay does
    /// when the viewer asks for it. In a match that is played it would be a cheat, so it is refused there. The
    /// simulation knows nothing of it.
    pub reveal: bool,
    /// `--woods LIST` (WP11.20w-1): which cures of a wood's cost are on (`all`, the default, `none`, or names with
    /// commas; [`crate::woods`]). For a measurement.
    pub woods: crate::woods::WoodCures,
    /// `--waves FILE` (WP11.20w-1, only with `--match`): waves of units fight in the match at the sites of this file,
    /// which has the format of `skirmish.ron`. Not with a record, a replay, a save or a load, whose files know
    /// nothing of the waves.
    pub waves: Option<PathBuf>,
    /// `--replay FILE` (WP1.16a, only with `--match`): play a save file or a record (`--record`) from the
    /// match's start, without anyone at the keyboard. Since WP13.2a it is tick-exact: the sim thread feeds each
    /// command at the tick it arrived at, runs no AI, takes no command and holds at the end of the log. A save
    /// file (`SFSG`) gives the match and the AI level and proves the replay against its stored checksum; a
    /// record has none (`docs/rules/save.md` "WP13.2", `docs/rules/hitch_log.md`).
    pub replay: Option<PathBuf>,
    /// `--save-at TICK FILE` (WP13.1e-3, only with a match): save the match to `FILE` at the save point of tick
    /// `TICK` (after that many ticks have run), exactly, and play on (`docs/rules/save.md`).
    pub save_at: Option<(u64, PathBuf)>,
    /// `--load FILE` (WP13.1e-3): play the match saved in `FILE` from its save instead of from the start. The
    /// match and the AI level are the file's; a `--match` or `--ai` given with it must be the file's.
    pub load: Option<PathBuf>,
    /// Why the options cannot start a game that `--load` asks for (`--load` with `--replay`): the start is
    /// refused with this, it is not a warning.
    pub load_refused: Option<String>,
    /// Flags that were given but could not be used.
    pub warnings: Vec<String>,
}

impl Options {
    /// The options for `preset` and the command line `args` (without the
    /// program name).
    pub fn parse(preset: Preset, args: impl IntoIterator<Item = String>) -> Self {
        let demo = preset == Preset::Demo;
        let mut o = Options {
            preset,
            scene: if demo { Scene::Crowd } else { Scene::Sandbox },
            units: if demo { DEMO_UNITS } else { 0 },
            landmarks: true,
            models: demo.then(|| DEMO_PACK.to_owned()),
            role_models: true,
            map_dir: None,
            map_cells: DEFAULT_MAP_CELLS,
            exit_after: None,
            auto_zoom: false,
            panels: false,
            no_hud: false,
            loading_screen: false,
            grid: false,
            fog: false,
            lod_tint: false,
            hover: None,
            build: None,
            build_at: None,
            unit_display: UnitDisplay::Auto,
            zoom: None,
            focus: None,
            frame_cap: None,
            lod_px: None,
            lod_level: None,
            ra_audio: None,
            bench: None,
            shots: None,
            shots_tick: 0,
            briefing: None,
            shots_zooms: None,
            grade: None,
            light: None,
            shadows: true,
            msaa: DEFAULT_MSAA,
            surface: true,
            ao: true,
            dress: true,
            ao_debug: false,
            haze: true,
            bloom: true,
            dust: true,
            dust_crowd: false,
            gear: true,
            decals: true,
            decals_full: false,
            smoke: true,
            smoke_full: false,
            fx_full: false,
            sprites: true,
            fight: false,
            harvest: false,
            anim_trial: false,
            terrain_photo: false,
            splat: true,
            tufts: true,
            water: true,
            vehicle_trial: false,
            gear_trial: false,
            match_file: None,
            ai_level: None,
            ai_refused: None,
            screen: ScreenMode::Windowed,
            present: Present::Vsync,
            screen_given: false,
            present_given: false,
            menu: false,
            open_menu: None,
            reserve: true,
            sim_delay: Duration::ZERO,
            record: None,
            hitch_log: None,
            gpu_times: false,
            reveal: false,
            woods: crate::woods::WoodCures::ALL,
            waves: None,
            replay: None,
            save_at: None,
            load: None,
            load_refused: None,
            warnings: Vec::new(),
        };
        let mut units_given = false;
        let mut bench = false;
        let mut bench_seconds = DEFAULT_BENCH_SECONDS;
        let mut bench_frames = None;
        let mut bench_out = PathBuf::from("bench.json");
        let mut screen_given = false;
        let mut present_given = false;
        // A flag that chooses or tunes the scene: the player who gave it does not want the menu.
        let mut scene_flag = false;
        // `--ai LEVEL` (WP9.4c): checked against the scene once every flag has been read.
        let mut ai_given = false;
        let mut ai_value: Option<String> = None;

        let mut args = args.into_iter().peekable();
        while let Some(arg) = args.next() {
            // The value of a flag; a missing one is reported once.
            let mut value = |warnings: &mut Vec<String>| {
                let v = args.next();
                if v.is_none() {
                    warnings.push(format!("{arg} needs a value"));
                }
                v
            };
            match arg.as_str() {
                "--units" => {
                    scene_flag = true;
                    if let Some(v) = value(&mut o.warnings) {
                        match v.parse() {
                            Ok(n) => {
                                o.units = n;
                                units_given = true;
                            }
                            Err(_) => o.warnings.push(format!("--units {v}: not a number")),
                        }
                    }
                }
                "--models" => {
                    if let Some(v) = value(&mut o.warnings) {
                        o.role_models = v != "none";
                        o.models = (v != "none").then_some(v);
                    }
                }
                "--crowd" => {
                    o.scene = Scene::Crowd;
                    scene_flag = true;
                }
                "--sandbox" => {
                    o.scene = Scene::Sandbox;
                    scene_flag = true;
                }
                "--menu" => {
                    let name = value(&mut o.warnings);
                    match name.as_deref().map(crate::menu::Preset::parse) {
                        Some(Some(preset)) => o.open_menu = Some(preset),
                        Some(None) => o.warnings.push(format!(
                            "--menu {}: expected start, pause, saves, skirmish, campaign, keys, graphics, accessibility or sound",
                            name.unwrap_or_default()
                        )),
                        None => {}
                    }
                }
                "--match" => {
                    // A file name follows, or the next flag does (or nothing): the default match.
                    o.scene = Scene::Match;
                    scene_flag = true;
                    o.match_file = Some(
                        args.next_if(|next| !next.starts_with("--"))
                            .map(PathBuf::from),
                    );
                }
                "--ai" => {
                    ai_given = true;
                    ai_value = args.next_if(|next| !next.starts_with("--"));
                }
                "--map" => o.map_dir = value(&mut o.warnings),
                "--map-cells" => {
                    if let Some(v) = value(&mut o.warnings) {
                        match v.parse::<u32>() {
                            Ok(n) if (1..=256).contains(&n) => o.map_cells = n,
                            _ => o
                                .warnings
                                .push(format!("--map-cells {v}: expected 1 to 256")),
                        }
                    }
                }
                "--exit-after" => {
                    if let Some(v) = value(&mut o.warnings) {
                        match v.parse::<f64>() {
                            Ok(s) if s >= 0.0 && s.is_finite() => {
                                o.exit_after = Some(Duration::from_secs_f64(s));
                            }
                            _ => o.warnings.push(format!("--exit-after {v}: not seconds")),
                        }
                    }
                }
                "--auto-zoom" => o.auto_zoom = true,
                "--debug-ui" => o.panels = true,
                "--no-hud" => o.no_hud = true,
                "--loading-screen" => o.loading_screen = true,
                "--debug-grid" => o.grid = true,
                "--debug-fog" => o.fog = true,
                "--debug-lod" => o.lod_tint = true,
                "--hover" => {
                    o.hover = value(&mut o.warnings).and_then(|v| {
                        let (x, y) = v.split_once(',')?;
                        Some((x.parse().ok()?, y.parse().ok()?))
                    });
                }
                "--build" => {
                    scene_flag = true;
                    o.build = value(&mut o.warnings);
                }
                "--build-at" => {
                    scene_flag = true;
                    o.build_at = value(&mut o.warnings).and_then(|v| {
                        let (x, y) = v.split_once(',')?;
                        Some((x.parse().ok()?, y.parse().ok()?))
                    });
                    if o.build_at.is_none() {
                        o.warnings.push("--build-at: expected x,y in cells".into());
                    }
                }
                "--unit-display" => {
                    o.unit_display = match value(&mut o.warnings).as_deref() {
                        Some("models") => UnitDisplay::Models,
                        Some("icons") => UnitDisplay::Icons,
                        _ => UnitDisplay::Auto,
                    };
                }
                "--zoom" => o.zoom = value(&mut o.warnings).and_then(|v| v.parse().ok()),
                "--focus" => {
                    o.focus = value(&mut o.warnings).and_then(|v| {
                        let (x, z) = v.split_once(',')?;
                        Some((x.parse().ok()?, z.parse().ok()?))
                    });
                }
                "--frame-cap" => o.frame_cap = value(&mut o.warnings).and_then(|v| v.parse().ok()),
                "--lod-px" => o.lod_px = value(&mut o.warnings).and_then(|v| v.parse().ok()),
                "--lod-level" => o.lod_level = value(&mut o.warnings).and_then(|v| v.parse().ok()),
                "--ra-audio" => o.ra_audio = value(&mut o.warnings),
                "--bench" => bench = true,
                "--seconds" => {
                    if let Some(v) = value(&mut o.warnings) {
                        match v.parse::<f64>() {
                            Ok(s) if s > 0.0 && s.is_finite() => bench_seconds = s,
                            _ => o
                                .warnings
                                .push(format!("--seconds {v}: not a positive number")),
                        }
                    }
                }
                "--frames" => {
                    if let Some(v) = value(&mut o.warnings) {
                        match v.parse::<u32>() {
                            Ok(n) if n > 0 => bench_frames = Some(n),
                            _ => o
                                .warnings
                                .push(format!("--frames {v}: not a positive number")),
                        }
                    }
                }
                "--bench-out" | "--out" => {
                    if let Some(v) = value(&mut o.warnings) {
                        bench_out = PathBuf::from(v);
                    }
                }
                "--shots" => o.shots = value(&mut o.warnings).map(PathBuf::from),
                "--shots-zooms" => {
                    if let Some(v) = value(&mut o.warnings) {
                        let zooms: Result<Vec<f64>, _> = v.split(',').map(str::parse).collect();
                        match zooms {
                            Ok(z) if !z.is_empty() && z.iter().all(|z| (0.0..=1.0).contains(z)) => {
                                o.shots_zooms = Some(z)
                            }
                            _ => o.warnings.push(format!(
                                "--shots-zooms {v}: expected zooms 0 to 1, comma separated"
                            )),
                        }
                    }
                }
                "--grade" => o.grade = value(&mut o.warnings),
                "--light" => o.light = value(&mut o.warnings),
                "--shadows" => match value(&mut o.warnings).as_deref() {
                    Some("on") => o.shadows = true,
                    Some("off") => o.shadows = false,
                    Some(v) => o
                        .warnings
                        .push(format!("--shadows {v}: expected on or off")),
                    None => {}
                },
                "--haze" => match value(&mut o.warnings).as_deref() {
                    Some("on") => o.haze = true,
                    Some("off") => o.haze = false,
                    Some(v) => o.warnings.push(format!("--haze {v}: expected on or off")),
                    None => {}
                },
                "--bloom" => match value(&mut o.warnings).as_deref() {
                    Some("on") => o.bloom = true,
                    Some("off") => o.bloom = false,
                    Some(v) => o.warnings.push(format!("--bloom {v}: expected on or off")),
                    None => {}
                },
                "--dust" => match value(&mut o.warnings).as_deref() {
                    Some("on") => o.dust = true,
                    Some("off") => o.dust = false,
                    Some(v) => o.warnings.push(format!("--dust {v}: expected on or off")),
                    None => {}
                },
                "--dust-crowd" => o.dust_crowd = true,
                "--ao-debug" => o.ao_debug = true,
                "--ao" => match value(&mut o.warnings).as_deref() {
                    Some("on") => o.ao = true,
                    Some("off") => o.ao = false,
                    Some(v) => o.warnings.push(format!("--ao {v}: expected on or off")),
                    None => {}
                },
                "--dress" => match value(&mut o.warnings).as_deref() {
                    Some("on") => o.dress = true,
                    Some("off") => o.dress = false,
                    Some(v) => o.warnings.push(format!("--dress {v}: expected on or off")),
                    None => {}
                },
                "--surface" => match value(&mut o.warnings).as_deref() {
                    Some("on") => o.surface = true,
                    Some("off") => o.surface = false,
                    Some(v) => o
                        .warnings
                        .push(format!("--surface {v}: expected on or off")),
                    None => {}
                },
                "--gear" => match value(&mut o.warnings).as_deref() {
                    Some("on") => o.gear = true,
                    Some("off") => o.gear = false,
                    Some(v) => o.warnings.push(format!("--gear {v}: expected on or off")),
                    None => {}
                },
                "--decals" => match value(&mut o.warnings).as_deref() {
                    Some("on") => o.decals = true,
                    Some("off") => o.decals = false,
                    Some(v) => o.warnings.push(format!("--decals {v}: expected on or off")),
                    None => {}
                },
                "--decals-full" => o.decals_full = true,
                "--smoke-full" => o.smoke_full = true,
                "--fx-full" => o.fx_full = true,
                "--sprites" => match value(&mut o.warnings).as_deref() {
                    Some("on") => o.sprites = true,
                    Some("off") => o.sprites = false,
                    Some(v) => o
                        .warnings
                        .push(format!("--sprites {v}: expected on or off")),
                    None => {}
                },
                "--smoke" => match value(&mut o.warnings).as_deref() {
                    Some("on") => o.smoke = true,
                    Some("off") => o.smoke = false,
                    Some(v) => o.warnings.push(format!("--smoke {v}: expected on or off")),
                    None => {}
                },
                "--msaa" => match value(&mut o.warnings).as_deref() {
                    Some("1") => o.msaa = 1,
                    Some("4") => o.msaa = 4,
                    Some(v) => o.warnings.push(format!("--msaa {v}: expected 1 or 4")),
                    None => {}
                },
                "--briefing" => o.briefing = value(&mut o.warnings),
                "--shots-tick" => {
                    if let Some(v) = value(&mut o.warnings) {
                        match v.parse() {
                            Ok(n) => o.shots_tick = n,
                            Err(_) => o.warnings.push(format!("--shots-tick {v}: not a number")),
                        }
                    }
                }
                "--fight" => {
                    o.fight = true;
                    scene_flag = true;
                }
                "--harvest" => {
                    o.harvest = true;
                    scene_flag = true;
                }
                "--anim-trial" => o.anim_trial = true,
                "--terrain-photo" => o.terrain_photo = true,
                "--splat" => match value(&mut o.warnings).as_deref() {
                    Some("on") => o.splat = true,
                    Some("off") => o.splat = false,
                    Some(v) => o.warnings.push(format!("--splat {v}: expected on or off")),
                    None => {}
                },
                "--tufts" => match value(&mut o.warnings).as_deref() {
                    Some("on") => o.tufts = true,
                    Some("off") => o.tufts = false,
                    Some(v) => o.warnings.push(format!("--tufts {v}: expected on or off")),
                    None => {}
                },
                "--water" => match value(&mut o.warnings).as_deref() {
                    Some("on") => o.water = true,
                    Some("off") => o.water = false,
                    Some(v) => o.warnings.push(format!("--water {v}: expected on or off")),
                    None => {}
                },
                "--vehicle-trial" => o.vehicle_trial = true,
                "--gear-trial" => o.gear_trial = true,
                "--windowed" => {
                    o.screen = ScreenMode::Windowed;
                    screen_given = true;
                }
                "--fullscreen" => {
                    o.screen = ScreenMode::Borderless;
                    screen_given = true;
                }
                "--resolution" => {
                    if let Some(v) = value(&mut o.warnings) {
                        match v.split_once('x').and_then(|(w, h)| {
                            Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))
                        }) {
                            Some((width, height)) if width > 0 && height > 0 => {
                                o.screen = ScreenMode::Fixed { width, height };
                                screen_given = true;
                            }
                            _ => o
                                .warnings
                                .push(format!("--resolution {v}: expected WIDTHxHEIGHT")),
                        }
                    }
                }
                "--present" => {
                    if let Some(v) = value(&mut o.warnings) {
                        match v.as_str() {
                            "vsync" => o.present = Present::Vsync,
                            "uncapped" | "immediate" | "mailbox" => o.present = Present::Uncapped,
                            _ => o
                                .warnings
                                .push(format!("--present {v}: expected vsync or uncapped")),
                        }
                        present_given = true;
                    }
                }
                "--no-reserve" => o.reserve = false,
                "--record" => o.record = value(&mut o.warnings).map(PathBuf::from),
                "--hitch-log" => o.hitch_log = value(&mut o.warnings).map(PathBuf::from),
                "--gpu-times" => o.gpu_times = true,
                "--reveal" => o.reveal = true,
                "--woods" => {
                    if let Some(list) = value(&mut o.warnings) {
                        match crate::woods::WoodCures::parse(&list) {
                            Ok(cures) => o.woods = cures,
                            Err(e) => o.warnings.push(format!("--woods {list}: {e}")),
                        }
                    }
                }
                "--waves" => o.waves = value(&mut o.warnings).map(PathBuf::from),
                "--replay" => o.replay = value(&mut o.warnings).map(PathBuf::from),
                "--save-at" => {
                    let tick = value(&mut o.warnings);
                    let file = value(&mut o.warnings);
                    match (tick.as_deref().map(str::parse::<u64>), file) {
                        (Some(Ok(t)), Some(f)) if t >= 1 => {
                            o.save_at = Some((t, PathBuf::from(f)));
                        }
                        (Some(_), Some(_)) => o.warnings.push(format!(
                            "--save-at {}: expected a tick of 1 or more and a file",
                            tick.unwrap_or_default()
                        )),
                        _ => {}
                    }
                }
                "--load" => {
                    if let Some(file) = value(&mut o.warnings) {
                        o.load = Some(PathBuf::from(file));
                        o.scene = Scene::Match;
                        scene_flag = true;
                    }
                }
                "--sim-delay-ms" => {
                    if let Some(v) = value(&mut o.warnings) {
                        match v.parse::<u32>() {
                            Ok(ms) if ms <= 10_000 => {
                                o.sim_delay = Duration::from_millis(u64::from(ms));
                            }
                            _ => o
                                .warnings
                                .push(format!("--sim-delay-ms {v}: expected 0 to 10000")),
                        }
                    }
                }
                _ => {}
            }
        }

        // The level of the computer opponent (WP9.4c): only with a match, and only a shipped one. A refused
        // flag stops the start (`sf_game::run`), it is not a warning: a player who asked for `hard` and got
        // `normal` would not know.
        if ai_given {
            let levels = crate::ai_level::AiLevels::embedded();
            match (&ai_value, o.scene == Scene::Match) {
                (_, false) => {
                    o.ai_refused =
                        Some("--ai needs --match: the sandbox has no computer opponent".to_owned());
                }
                (None, _) => {
                    o.ai_refused = Some(format!(
                        "--ai needs a level: the shipped levels are {}",
                        levels.list_text()
                    ));
                }
                (Some(v), true) => match levels.find(v) {
                    Some(level) => o.ai_level = Some(level.to_owned()),
                    None => {
                        o.ai_refused = Some(format!(
                            "--ai {v}: unknown level, the shipped levels are {}",
                            levels.list_text()
                        ));
                    }
                },
            }
        }
        // The record is of a match: the world it is made of is the match file's (`docs/rules/hitch_log.md`).
        if o.record.is_some() && o.scene != Scene::Match {
            o.warnings
                .push("--record needs --match: nothing is recorded".to_owned());
            o.record = None;
        }
        if o.replay.is_some() && o.scene != Scene::Match {
            o.warnings
                .push("--replay needs --match: nothing is replayed".to_owned());
            o.replay = None;
        }
        // Only a match can be saved (WP13.1e-3); a replay is not a game of its own to load into.
        if o.save_at.is_some() && o.scene != Scene::Match {
            o.warnings
                .push("--save-at needs --match or --load: nothing is saved".to_owned());
            o.save_at = None;
        }
        if o.save_at.is_some() && o.replay.is_some() {
            o.warnings
                .push("--save-at with --replay: a replayed game cannot be saved".to_owned());
            o.save_at = None;
        }
        if o.load.is_some() && o.replay.is_some() {
            o.load_refused = Some(
                "--load cannot be used with --replay: a replay plays a file from the match's start"
                    .to_owned(),
            );
        }
        let world_file =
            o.record.is_some() || o.replay.is_some() || o.save_at.is_some() || o.load.is_some();
        if o.waves.is_some() && (o.scene != Scene::Match || world_file) {
            o.warnings.push(
                "--waves needs --match, without --record, --replay, --save-at or --load: no waves"
                    .to_owned(),
            );
            o.waves = None;
        }
        if o.reveal && o.shots.is_none() && !o.gpu_times {
            o.warnings.push(
                "--reveal is only for pictures and measurements (--shots, --gpu-times): the fog stays"
                    .to_owned(),
            );
            o.reveal = false;
        }
        // The viewer's crowd is the old 2,000 placeholder units.
        if !demo && o.scene == Scene::Crowd && !units_given {
            o.units = GAME_UNITS;
        }
        o.screen_given = screen_given;
        o.present_given = present_given;
        // The start menu (WP11.5a): the plain `sf_game`, or `--menu start`. Anything that names what to
        // run, or measures, or screenshots, or ends by itself skips it.
        let plain = !demo && !scene_flag && !bench && o.shots.is_none() && o.exit_after.is_none();
        o.menu = match o.open_menu {
            Some(preset) => !demo && preset == crate::menu::Preset::Start,
            None => plain,
        };
        o.landmarks = !o.menu;
        if bench {
            o.bench = Some(BenchOptions {
                seconds: bench_seconds,
                frames: bench_frames,
                out: bench_out,
            });
            // The benchmark runs in real fullscreen at the reference
            // resolution and without vsync unless told otherwise.
            if !screen_given {
                o.screen = ScreenMode::Fixed {
                    width: BENCH_RESOLUTION.0,
                    height: BENCH_RESOLUTION.1,
                };
            }
            if !present_given {
                o.present = Present::Uncapped;
            }
        }
        o
    }

    /// The options of this process.
    pub fn from_env(preset: Preset) -> Self {
        Self::parse(preset, std::env::args().skip(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(preset: Preset, line: &str) -> Options {
        Options::parse(preset, line.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn the_cures_of_the_woods_are_on_unless_a_list_says_otherwise() {
        use crate::woods::WoodCures;
        assert_eq!(parse(Preset::Game, "").woods, WoodCures::ALL);
        assert_eq!(parse(Preset::Game, "--woods none").woods, WoodCures::NONE);
        let two = parse(Preset::Game, "--woods levels,taps").woods;
        assert!(two.levels && two.taps && !two.shadow);
        let o = parse(Preset::Game, "--woods oak");
        assert_eq!(o.woods, WoodCures::ALL);
        assert!(o.warnings.iter().any(|w| w.contains("--woods oak")));
    }

    #[test]
    fn the_whole_map_is_shown_only_to_a_picture_or_a_measurement() {
        for line in [
            "--match --reveal --shots out",
            "--gpu-times --match --reveal",
        ] {
            let o = parse(Preset::Game, line);
            assert!(
                o.reveal && o.warnings.is_empty(),
                "{line}: {:?}",
                o.warnings
            );
        }
        for line in [
            "--match --reveal",
            "--reveal",
            "--match --reveal --exit-after 5",
        ] {
            let o = parse(Preset::Game, line);
            assert!(!o.reveal, "{line}");
            assert_eq!(o.warnings.len(), 1, "{line}: {:?}", o.warnings);
            assert!(o.warnings[0].contains("--reveal is only for"), "{line}");
        }
        assert!(!parse(Preset::Game, "--match --shots out").reveal);
    }

    #[test]
    fn waves_need_a_match_that_no_file_describes() {
        let o = parse(Preset::Game, "--match m2_ai --waves w.ron");
        assert_eq!(o.waves, Some(PathBuf::from("w.ron")));
        assert!(o.warnings.is_empty(), "{:?}", o.warnings);
        for line in [
            "--waves w.ron",
            "--match --waves w.ron --record a.ron",
            "--match --waves w.ron --replay a.ron",
            "--match --waves w.ron --save-at 20 a.sav",
            "--waves w.ron --load a.sav",
        ] {
            let o = parse(Preset::Game, line);
            assert_eq!(o.waves, None, "{line}");
            assert_eq!(o.warnings.len(), 1, "{line}: {:?}", o.warnings);
        }
    }

    #[test]
    fn grade_names_a_preset_and_defaults_to_the_file() {
        assert_eq!(parse(Preset::Game, "").grade, None);
        assert_eq!(
            parse(Preset::Game, "--grade dusk").grade.as_deref(),
            Some("dusk")
        );
    }

    #[test]
    fn the_running_gear_is_on_unless_switched_off() {
        assert!(parse(Preset::Game, "").gear);
        assert!(!parse(Preset::Game, "--gear off").gear);
        assert!(parse(Preset::Game, "--gear on").gear);
        let o = parse(Preset::Game, "--gear maybe");
        assert!(o.gear && o.warnings.iter().any(|w| w.contains("--gear")));
    }

    #[test]
    fn the_ambient_occlusion_is_on_unless_switched_off() {
        assert!(parse(Preset::Game, "").ao);
        assert!(!parse(Preset::Game, "").ao_debug);
        assert!(parse(Preset::Game, "--ao-debug").ao_debug);
        assert!(!parse(Preset::Game, "--ao off").ao);
        assert!(parse(Preset::Game, "--ao on").ao);
        let o = parse(Preset::Game, "--ao maybe");
        assert!(o.ao && o.warnings.iter().any(|w| w.contains("--ao")));
    }

    #[test]
    fn the_outcrops_are_on_unless_switched_off() {
        assert!(parse(Preset::Game, "").dress);
        assert!(!parse(Preset::Game, "--dress off").dress);
        assert!(parse(Preset::Game, "--dress on").dress);
        let o = parse(Preset::Game, "--dress maybe");
        assert!(o.dress && o.warnings.iter().any(|w| w.contains("--dress")));
    }

    #[test]
    fn the_dust_is_on_unless_switched_off() {
        assert!(parse(Preset::Game, "").dust);
        assert!(!parse(Preset::Game, "--dust off").dust);
        assert!(parse(Preset::Game, "--dust on").dust);
        let o = parse(Preset::Game, "--dust maybe");
        assert!(o.dust && o.warnings.iter().any(|w| w.contains("--dust")));
    }

    #[test]
    fn the_crowd_throws_no_dust_unless_asked() {
        assert!(!parse(Preset::Game, "").dust_crowd);
        assert!(parse(Preset::Game, "--dust-crowd").dust_crowd);
    }

    #[test]
    fn the_bloom_is_on_unless_switched_off() {
        assert!(parse(Preset::Game, "").bloom);
        assert!(!parse(Preset::Game, "--bloom off").bloom);
        assert!(parse(Preset::Game, "--bloom on").bloom);
        let o = parse(Preset::Game, "--bloom maybe");
        assert!(o.bloom && o.warnings.iter().any(|w| w.contains("--bloom")));
    }

    #[test]
    fn the_distance_haze_is_on_unless_switched_off() {
        assert!(parse(Preset::Game, "").haze);
        assert!(!parse(Preset::Game, "--haze off").haze);
        assert!(parse(Preset::Game, "--haze on").haze);
        let o = parse(Preset::Game, "--haze maybe");
        assert!(o.haze && o.warnings.iter().any(|w| w.contains("--haze")));
    }

    #[test]
    fn the_surface_shading_is_on_unless_switched_off() {
        assert!(parse(Preset::Game, "").surface);
        assert!(!parse(Preset::Game, "--surface off").surface);
        assert!(parse(Preset::Game, "--surface on").surface);
        let o = parse(Preset::Game, "--surface maybe");
        assert!(o.surface && o.warnings.iter().any(|w| w.contains("--surface")));
    }

    #[test]
    fn shadows_are_on_unless_switched_off() {
        assert!(parse(Preset::Game, "").shadows);
        assert!(!parse(Preset::Game, "--shadows off").shadows);
        assert!(parse(Preset::Game, "--shadows on").shadows);
        let o = parse(Preset::Game, "--shadows maybe");
        assert!(o.shadows && o.warnings.iter().any(|w| w.contains("--shadows")));
    }

    #[test]
    fn smoke_is_soft_unless_switched_off() {
        assert!(parse(Preset::Game, "").smoke);
        assert!(!parse(Preset::Game, "--smoke off").smoke);
        assert!(parse(Preset::Game, "--smoke on").smoke);
        assert!(!parse(Preset::Game, "").smoke_full);
        assert!(parse(Preset::Game, "--smoke-full").smoke_full);
        assert!(!parse(Preset::Game, "").fx_full);
        assert!(parse(Preset::Game, "--fx-full").fx_full);
        assert!(parse(Preset::Game, "").sprites);
        assert!(!parse(Preset::Game, "--sprites off").sprites);
        assert!(!parse(Preset::Game, "--sprites maybe").warnings.is_empty());
        let o = parse(Preset::Game, "--smoke maybe");
        assert!(o.smoke && o.warnings.iter().any(|w| w.contains("--smoke")));
    }

    #[test]
    fn decals_are_on_unless_switched_off() {
        assert!(parse(Preset::Game, "").decals);
        assert!(!parse(Preset::Game, "").decals_full);
        assert!(!parse(Preset::Game, "--decals off").decals);
        assert!(parse(Preset::Game, "--decals on").decals);
        assert!(parse(Preset::Game, "--decals-full").decals_full);
        let o = parse(Preset::Game, "--decals maybe");
        assert!(o.decals && o.warnings.iter().any(|w| w.contains("--decals")));
    }

    #[test]
    fn msaa_takes_one_or_four() {
        assert_eq!(DEFAULT_MSAA, 4, "measured in docs/rules/msaa.md");
        assert_eq!(parse(Preset::Game, "").msaa, 4);
        assert_eq!(parse(Preset::Game, "--msaa 1").msaa, 1);
        assert_eq!(parse(Preset::Game, "--msaa 4").msaa, 4);
        let o = parse(Preset::Game, "--msaa 2");
        assert!(o.msaa == DEFAULT_MSAA && o.warnings.iter().any(|w| w.contains("--msaa")));
    }

    #[test]
    fn light_names_a_preset_and_defaults_to_the_match_or_the_file() {
        assert_eq!(parse(Preset::Game, "").light, None);
        assert_eq!(
            parse(Preset::Game, "--light overcast").light.as_deref(),
            Some("overcast")
        );
    }

    #[test]
    fn the_presets_differ_in_their_defaults_only() {
        let game = parse(Preset::Game, "");
        assert_eq!(
            (game.scene, game.units, game.models.as_deref()),
            (Scene::Sandbox, 0, None)
        );
        assert!(game.role_models);
        assert!(!game.landmarks && !parse(Preset::Game, "--menu start").landmarks);
        assert!(
            parse(Preset::Game, "--sandbox").landmarks && parse(Preset::Game, "--crowd").landmarks
        );
        let demo = parse(Preset::Demo, "");
        assert_eq!(
            (demo.scene, demo.units, demo.models.as_deref()),
            (Scene::Crowd, DEMO_UNITS, Some(DEMO_PACK))
        );
        assert_eq!(demo.map_cells, 256);
        assert!(demo.bench.is_none() && demo.shots.is_none());
        assert_eq!(demo.present, Present::Vsync);
        assert_eq!(demo.screen, ScreenMode::Windowed);
        assert!(demo.reserve);
    }

    /// `sf_demo --bench --fight` is the combat benchmark of M0c (WP5.6b): the demo's crowd scene with the
    /// skirmish; the plain `--bench` stays the fight-free benchmark of M0 and M0b.
    #[test]
    fn bench_with_fight_is_the_combat_benchmark_and_plain_bench_has_no_fight() {
        let o = parse(Preset::Demo, "--bench --fight");
        assert_eq!(
            (o.scene, o.units, o.fight),
            (Scene::Crowd, DEMO_UNITS, true)
        );
        assert!(o.bench.is_some());
        assert_eq!(o.models.as_deref(), Some(DEMO_PACK), "the same pack as M0");
        let plain = parse(Preset::Demo, "--bench");
        assert!(!plain.fight && plain.bench.is_some());
    }

    /// `--match` (WP7.6) starts the match scene; a file name after it is the match file, a flag after it
    /// is not eaten, and without the flag there is no match.
    #[test]
    fn match_takes_an_optional_file_and_sets_the_scene() {
        let plain = parse(Preset::Game, "");
        assert_eq!((plain.scene, plain.match_file), (Scene::Sandbox, None));
        let o = parse(Preset::Game, "--match");
        assert_eq!((o.scene, o.match_file), (Scene::Match, Some(None)));
        let o = parse(
            Preset::Game,
            "--match assets/matches/other.ron --exit-after 3",
        );
        assert_eq!(o.scene, Scene::Match);
        assert_eq!(
            o.match_file,
            Some(Some(PathBuf::from("assets/matches/other.ron")))
        );
        assert_eq!(o.exit_after, Some(Duration::from_secs(3)));
        // A bare name is kept as given; `matchplay::file_path` looks it up under assets/matches (WP9.1d).
        let o = parse(Preset::Game, "--match m1_ai");
        assert_eq!(o.match_file, Some(Some(PathBuf::from("m1_ai"))));
        // The next flag is not taken for a file name.
        let o = parse(Preset::Game, "--match --harvest");
        assert_eq!((o.scene, o.match_file), (Scene::Match, Some(None)));
        assert!(o.harvest);
        assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    }

    #[test]
    fn the_viewer_can_still_show_the_old_crowd() {
        let o = parse(Preset::Game, "--crowd");
        assert_eq!((o.scene, o.units), (Scene::Crowd, GAME_UNITS));
        let o = parse(Preset::Game, "--crowd --units 300 --models testpack");
        assert_eq!((o.scene, o.units), (Scene::Crowd, 300));
        assert_eq!(o.models.as_deref(), Some("testpack"));
        // Extra wanderers on top of the sandbox.
        let o = parse(Preset::Game, "--units 500");
        assert_eq!((o.scene, o.units), (Scene::Sandbox, 500));
        // The demo is the crowd whatever else is said, unless asked for the sandbox.
        assert_eq!(parse(Preset::Demo, "--bench").scene, Scene::Crowd);
        assert_eq!(parse(Preset::Demo, "--sandbox").scene, Scene::Sandbox);
        // `--models none` turns the glTF models of the roles off too.
        let o = parse(Preset::Game, "--models none");
        assert!(!o.role_models && o.models.is_none());
    }

    #[test]
    fn flags_override_the_preset() {
        let o = parse(
            Preset::Demo,
            "--units 123 --models none --map-cells 64 --no-reserve",
        );
        assert_eq!(o.units, 123);
        assert_eq!(o.models, None);
        assert_eq!(o.map_cells, 64);
        assert!(!o.reserve);
        assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    }

    #[test]
    fn bench_means_fullscreen_1080p_without_vsync() {
        let o = parse(Preset::Demo, "--bench");
        let b = o.bench.expect("bench");
        assert_eq!(b.seconds, DEFAULT_BENCH_SECONDS);
        assert_eq!(b.out, PathBuf::from("bench.json"));
        assert_eq!(
            o.screen,
            ScreenMode::Fixed {
                width: 1920,
                height: 1080
            }
        );
        assert_eq!(o.present, Present::Uncapped);
    }

    #[test]
    fn bench_defaults_can_be_overridden() {
        let o = parse(
            Preset::Demo,
            "--bench --frames 300 --windowed --present vsync --out /tmp/x.json",
        );
        let b = o.bench.expect("bench");
        assert_eq!(b.frames, Some(300));
        assert_eq!(b.out, PathBuf::from("/tmp/x.json"));
        assert_eq!(o.screen, ScreenMode::Windowed);
        assert_eq!(o.present, Present::Vsync);
        let o = parse(Preset::Demo, "--bench --resolution 1280x720");
        assert_eq!(
            o.screen,
            ScreenMode::Fixed {
                width: 1280,
                height: 720
            }
        );
    }

    #[test]
    fn bad_values_are_reported_and_ignored() {
        let o = parse(
            Preset::Game,
            "--units many --map-cells 999 --resolution big --exit-after",
        );
        assert_eq!(o.units, 0);
        assert_eq!(o.map_cells, DEFAULT_MAP_CELLS);
        assert_eq!(o.screen, ScreenMode::Windowed);
        assert_eq!(o.warnings.len(), 4, "{:?}", o.warnings);
    }

    #[test]
    fn the_old_viewer_flags_still_parse() {
        let o = parse(
            Preset::Game,
            "--hover 10,20 --zoom 0.5 --focus 100,200 --unit-display icons --debug-ui \
             --lod-px 3 --lod-level 2 --exit-after 1.5 --auto-zoom --frame-cap 30",
        );
        assert_eq!(o.hover, Some((10.0, 20.0)));
        assert_eq!(o.zoom, Some(0.5));
        assert_eq!(o.focus, Some((100.0, 200.0)));
        assert_eq!(o.unit_display, UnitDisplay::Icons);
        assert!(o.panels && o.auto_zoom);
        assert_eq!((o.lod_px, o.lod_level), (Some(3.0), Some(2)));
        assert_eq!(o.exit_after, Some(Duration::from_millis(1500)));
        assert_eq!(o.frame_cap, Some(30));
        assert!(o.warnings.is_empty());
    }

    /// The start menu (WP11.5a) is for the plain `sf_game`. A flag that names what to run, a benchmark,
    /// a screenshot run or one that ends by itself keeps the old behaviour: no menu in its way.
    #[test]
    fn the_start_menu_is_for_the_plain_game_and_every_flag_that_names_a_run_skips_it() {
        assert!(parse(Preset::Game, "").menu);
        // Flags that are about how the window looks or sounds are not about what to run.
        assert!(
            parse(
                Preset::Game,
                "--windowed --present vsync --debug-ui --ra-audio x"
            )
            .menu
        );
        for line in [
            "--sandbox",
            "--match",
            "--match assets/matches/m1.ron",
            "--crowd",
            "--fight",
            "--harvest",
            "--build power_plant",
            "--build-at 3,4",
            "--units 100",
            "--bench",
            "--shots out",
            "--exit-after 3",
        ] {
            let o = parse(Preset::Game, line);
            assert!(!o.menu, "{line}");
        }
        // The engine demo has no menu, whatever it is given.
        assert!(!parse(Preset::Demo, "").menu);
        assert!(!parse(Preset::Demo, "--menu start").menu);
    }

    #[test]
    fn the_loading_screen_is_a_flag_and_off_by_default() {
        assert!(!parse(Preset::Game, "--match").loading_screen);
        assert!(parse(Preset::Game, "--match --loading-screen").loading_screen);
    }

    #[test]
    fn no_hud_is_a_flag_and_off_by_default() {
        assert!(!parse(Preset::Game, "").no_hud);
        assert!(parse(Preset::Game, "--no-hud").no_hud);
        assert!(parse(Preset::Game, "--match --no-hud --zoom 0.3").no_hud);
    }

    #[test]
    fn menu_opens_a_menu_for_screenshots_and_start_asks_for_the_start_menu() {
        use crate::menu::Preset as Menu;
        let o = parse(Preset::Game, "--menu start --exit-after 2");
        assert!(o.menu && o.open_menu == Some(Menu::Start));
        for (name, preset) in [
            ("pause", Menu::Pause),
            ("keys", Menu::Keys),
            ("graphics", Menu::Graphics),
            ("accessibility", Menu::Accessibility),
            ("sound", Menu::Sound),
        ] {
            let o = parse(Preset::Game, &format!("--match --menu {name} --shots out"));
            assert_eq!((o.open_menu, o.menu), (Some(preset), false), "{name}");
            assert_eq!(o.scene, Scene::Match);
        }
        let o = parse(Preset::Game, "--menu lobby");
        assert_eq!(o.open_menu, None);
        assert_eq!(o.warnings.len(), 1, "{:?}", o.warnings);
        assert_eq!(parse(Preset::Game, "--menu").warnings.len(), 1);
    }

    /// A window flag is remembered as given, so that it can win over the player's settings.
    #[test]
    fn the_window_flags_are_remembered_for_the_settings() {
        let o = parse(Preset::Game, "");
        assert!(!o.screen_given && !o.present_given);
        for line in ["--windowed", "--fullscreen", "--resolution 800x600"] {
            assert!(parse(Preset::Game, line).screen_given, "{line}");
        }
        let o = parse(Preset::Game, "--present uncapped");
        assert!(o.present_given && !o.screen_given);
    }

    #[test]
    fn sim_delay_is_off_by_default_and_takes_milliseconds() {
        assert_eq!(parse(Preset::Game, "").sim_delay, Duration::ZERO);
        let o = parse(Preset::Game, "--sim-delay-ms 70");
        assert_eq!(o.sim_delay, Duration::from_millis(70));
        assert!(o.warnings.is_empty());
        let bad = parse(Preset::Game, "--sim-delay-ms slow");
        assert_eq!(bad.sim_delay, Duration::ZERO);
        assert_eq!(bad.warnings.len(), 1);
    }

    /// WP13.1e-3: `--save-at TICK FILE` needs a match (or `--load`), `--load FILE` is a match whose file and level
    /// come from the save, and `--load` with `--replay` does not start.
    #[test]
    fn save_at_takes_a_tick_and_a_file_and_load_is_a_match() {
        let o = parse(Preset::Game, "--match m1_ai --save-at 1500 a.sfsave");
        assert_eq!(o.save_at, Some((1_500, PathBuf::from("a.sfsave"))));
        let o = parse(Preset::Game, "--load a.sfsave");
        assert_eq!(o.load, Some(PathBuf::from("a.sfsave")));
        assert_eq!((o.scene, o.match_file.clone()), (Scene::Match, None));
        assert!(!o.menu, "a load names what to play");
        assert_eq!(o.load_refused, None);
        let o = parse(
            Preset::Game,
            "--load a.sfsave --save-at 2000 b.sfsave --ai normal",
        );
        assert_eq!(o.save_at, Some((2_000, PathBuf::from("b.sfsave"))));
        assert_eq!(o.ai_level.as_deref(), Some("normal"));
        for line in ["--save-at 10 x.sfsave", "--sandbox --save-at 10 x.sfsave"] {
            let o = parse(Preset::Game, line);
            assert_eq!(o.save_at, None, "{line}");
            assert!(o.warnings.iter().any(|w| w.starts_with("--save-at needs")));
        }
        for line in ["--match --save-at 0 x", "--match --save-at many x"] {
            let o = parse(Preset::Game, line);
            assert_eq!(o.save_at, None, "{line}");
            assert!(o.warnings.iter().any(|w| w.contains("expected a tick")));
        }
        let o = parse(Preset::Game, "--match --replay r.ron --save-at 10 x");
        assert_eq!(o.save_at, None);
        let o = parse(Preset::Game, "--load a.sfsave --replay r.ron");
        assert!(
            o.load_refused
                .as_deref()
                .unwrap()
                .starts_with("--load cannot be used with --replay")
        );
    }

    #[test]
    fn record_and_hitch_log_take_a_file_and_the_record_needs_a_match() {
        let o = parse(
            Preset::Game,
            "--match --record play.ron --hitch-log hitch.json",
        );
        assert_eq!(o.record, Some(PathBuf::from("play.ron")));
        assert_eq!(o.hitch_log, Some(PathBuf::from("hitch.json")));
        assert!(o.warnings.is_empty(), "{:?}", o.warnings);
        let plain = parse(Preset::Game, "");
        assert_eq!((plain.record, plain.hitch_log), (None, None));
        // The sandbox has no match file to name the world by: the flag is dropped, and said so.
        let sandbox = parse(Preset::Game, "--record play.ron");
        assert_eq!(sandbox.record, None);
        assert_eq!(sandbox.warnings.len(), 1, "{:?}", sandbox.warnings);
        // The hitch log works in every scene.
        assert_eq!(
            parse(Preset::Game, "--crowd --hitch-log h.json").hitch_log,
            Some(PathBuf::from("h.json"))
        );
        assert_eq!(parse(Preset::Game, "--hitch-log").warnings.len(), 1);
        // The GPU times are a switch, off unless asked for.
        assert!(!parse(Preset::Game, "--match").gpu_times);
        assert!(parse(Preset::Game, "--match --gpu-times").gpu_times);
        let replay = parse(Preset::Game, "--match --replay play.ron");
        assert_eq!(replay.replay, Some(PathBuf::from("play.ron")));
        assert_eq!(parse(Preset::Game, "--replay play.ron").replay, None);
    }

    /// `--ai LEVEL` (WP9.4c): with `--match` it sets the shipped level; without `--match`, without a value
    /// or with a level that is not shipped it is refused with a message (and sets no level), and without
    /// the flag nothing changes.
    #[test]
    fn ai_sets_the_level_of_a_match_and_is_refused_otherwise() {
        let plain = parse(Preset::Game, "--match m1_ai");
        assert_eq!(
            (plain.ai_level.clone(), plain.ai_refused.clone()),
            (None, None)
        );
        for level in ["easy", "normal", "hard", "unfair"] {
            let o = parse(Preset::Game, &format!("--match m1_ai --ai {level}"));
            assert_eq!(o.ai_level.as_deref(), Some(level));
            assert_eq!(o.ai_refused, None);
            assert_eq!(o.scene, Scene::Match);
        }
        // The flag may come first, and the match flag after it keeps its file name.
        let o = parse(Preset::Game, "--ai hard --match m1_ai");
        assert_eq!(o.ai_level.as_deref(), Some("hard"));
        assert_eq!(o.match_file, Some(Some(PathBuf::from("m1_ai"))));
        // No match: refused, naming the flag it needs.
        let o = parse(Preset::Game, "--ai hard");
        assert_eq!(o.ai_level, None);
        let e = o.ai_refused.expect("refused");
        assert!(e.contains("--ai needs --match"), "{e}");
        let o = parse(Preset::Game, "--sandbox --ai hard");
        assert!(o.ai_refused.is_some() && o.ai_level.is_none());
        // An unknown level names the shipped ones (and the one given).
        let o = parse(Preset::Game, "--match m1_ai --ai brutal");
        assert_eq!(o.ai_level, None);
        let e = o.ai_refused.expect("refused");
        assert!(
            e.contains("brutal") && e.contains("easy, normal, hard, unfair"),
            "{e}"
        );
        // Case matters: the levels are the profile names.
        assert!(
            parse(Preset::Game, "--match --ai Hard")
                .ai_refused
                .is_some()
        );
        // A missing value is refused too, and does not eat the next flag.
        let o = parse(Preset::Game, "--match --ai --harvest");
        assert!(o.ai_refused.expect("refused").contains("needs a level"));
        assert!(o.harvest);
        let o = parse(Preset::Game, "--match --ai");
        assert!(o.ai_refused.is_some());
    }

    #[test]
    fn the_terrain_photo_flag_is_off_by_default_and_is_not_a_scene_flag() {
        assert!(!parse(Preset::Game, "").terrain_photo);
        assert!(!parse(Preset::Game, "--match").terrain_photo);
        assert!(parse(Preset::Game, "--match --terrain-photo").terrain_photo);
        // It changes the look of a scene, it does not pick one: alone it leaves the menu as it was.
        assert_eq!(
            parse(Preset::Game, "--terrain-photo").menu,
            parse(Preset::Game, "").menu
        );
    }

    #[test]
    fn the_water_flag_is_on_by_default_and_accepts_on_or_off() {
        assert!(parse(Preset::Game, "").water);
        assert!(parse(Preset::Game, "--water on").water);
        assert!(!parse(Preset::Game, "--water off").water);
        let o = parse(Preset::Game, "--water maybe");
        assert!(o.water && o.warnings.iter().any(|w| w.contains("--water")));
    }

    #[test]
    fn the_tufts_flag_is_on_by_default_and_accepts_on_or_off() {
        assert!(parse(Preset::Game, "").tufts);
        assert!(parse(Preset::Game, "--tufts on").tufts);
        assert!(!parse(Preset::Game, "--tufts off").tufts);
        let o = parse(Preset::Game, "--tufts maybe");
        assert!(o.tufts && o.warnings.iter().any(|w| w.contains("--tufts")));
    }

    #[test]
    fn the_splat_flag_is_on_by_default_and_accepts_on_or_off() {
        assert!(parse(Preset::Game, "").splat);
        assert!(parse(Preset::Game, "--splat on").splat);
        assert!(!parse(Preset::Game, "--splat off").splat);
        let o = parse(Preset::Game, "--splat maybe");
        assert!(o.splat && o.warnings.iter().any(|w| w.contains("--splat")));
    }

    #[test]
    fn the_anim_trial_flag_is_off_by_default_and_is_not_a_scene_flag() {
        assert!(!parse(Preset::Game, "--match").anim_trial);
        assert!(!parse(Preset::Game, "").anim_trial);
        let o = parse(Preset::Game, "--match --anim-trial");
        assert!(o.anim_trial);
        // It changes the look of a scene, it does not pick one: alone it leaves the menu as it was.
        assert_eq!(
            parse(Preset::Game, "--anim-trial").menu,
            parse(Preset::Game, "").menu
        );
        assert!(parse(Preset::Game, "--anim-trial").anim_trial);
    }

    #[test]
    fn the_gear_trial_flag_is_off_by_default_and_is_not_a_scene_flag() {
        assert!(!parse(Preset::Game, "").gear_trial);
        assert!(!parse(Preset::Game, "--match").gear_trial);
        let o = parse(Preset::Game, "--crowd --fight --gear-trial");
        assert!(o.gear_trial && o.fight);
        // It changes the look of a scene, it does not pick one.
        assert_eq!(
            parse(Preset::Game, "--gear-trial").menu,
            parse(Preset::Game, "").menu
        );
    }

    #[test]
    fn the_vehicle_trial_flag_is_off_by_default_and_is_not_a_scene_flag() {
        assert!(!parse(Preset::Game, "--match").vehicle_trial);
        assert!(!parse(Preset::Game, "").vehicle_trial);
        assert!(!parse(Preset::Game, "--anim-trial").vehicle_trial);
        let o = parse(Preset::Game, "--fight --vehicle-trial");
        assert!(o.vehicle_trial && o.fight && !o.anim_trial);
        // It changes the look of a scene, it does not pick one: alone it leaves the menu as it was.
        assert_eq!(
            parse(Preset::Game, "--vehicle-trial").menu,
            parse(Preset::Game, "").menu
        );
    }
}
