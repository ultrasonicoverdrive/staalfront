//! The application: [`Runner`] is the `sf_engine` app of both binaries.
//!
//! It owns the handle of the sim thread, the camera, the instancer, the HUD
//! and the F1 panels, draws every frame from the newest snapshot the sim
//! thread published and, depending on the options, flies the benchmark path
//! ([`crate::bench`]) or takes the CI screenshots. See the crate docs for what
//! each part does.
//!
//! # The simulation is not here (WP1.15)
//!
//! The world lives on its own thread ([`crate::sim_thread`]). Everything in
//! this file that used to read it reads a [`SimSnapshot`] instead, taken once
//! per frame at the top of [`Runner::render`] (`self.snap`), and everything
//! that used to change it sends a command ([`commands::issue`]). The engine's
//! fixed step is not used: `fixed_update` does nothing, the sim thread has its
//! own 20 Hz clock, and the interpolation factor comes from the snapshot
//! ([`interpolation_alpha`]), not from the engine's accumulator.

use std::path::PathBuf;

#[cfg(test)]
mod anim_tests;
pub(crate) mod boot;
mod briefing;
mod campaign;
#[cfg(test)]
mod campaign_tests;
#[cfg(test)]
mod command_tests;
#[cfg(test)]
mod ground_dress_tests;
pub(crate) mod ground_start;
#[cfg(test)]
mod ground_start_tests;
#[cfg(test)]
mod last_match_tests;
#[cfg(test)]
mod low_water_tests;
mod map_choice;
#[cfg(test)]
mod map_choice_tests;
mod quick_save;
#[cfg(test)]
mod quick_save_tests;
mod replay;
#[cfg(test)]
mod replay_tests;
mod save;
#[cfg(test)]
mod save_tests;
#[cfg(test)]
mod scene_look_tests;
mod stage;
#[cfg(test)]
mod terrain_photo_tests;
#[cfg(test)]
mod trigger_tests;
#[cfg(test)]
mod vehicle_look_tests;
#[cfg(test)]
mod writer_tests;

mod writer;

pub use replay::prepare_replay;
pub use save::{SaveDone, prepare_load, write_atomic};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sf_audio::{AudioConfig, AudioSystem, Listener};
use sf_data::map::{Map, generate::generate_cells};
use sf_data::units::UnitDefs;
use sf_engine::winit::event::MouseButton;
use sf_engine::{Action, ActionState, App, Context, InputState, Resized, winit};
use sf_math::render_bridge::{METRES_PER_CELL, vec2_metres_to_cells};
use sf_render::camera::DVec2;
use sf_render::glb::{self, LoadedPack};
use sf_render::scene::world_markers;
use sf_render::{
    Blend, Camera, CameraConfig, CameraInput, DebugView, EyeView, FrameView, Frustum, GpuOptions,
    Ground, IconAtlas, InstanceStats, Instancer, LodConfig, ModelSet, Motion, Pick, PickQuery,
    PickVia, RectQuery, Renderer, ScreenRect, Style, TerrainGround, TerrainStats, UnitId,
};
use sf_sim::{EntityView, World};

use crate::announce::{self, Announcer, Facts};
use crate::args::{BenchOptions, Options, Scene};
use crate::bench::{self, FrameSample, Recorder, Report};
use crate::build_mode::BuildMode;
use crate::command_bar::{self, Aim, Aiming, CommandButton};
use crate::commands;
use crate::construction_view;
use crate::cursor::{self, CursorArt, CursorKind, Hover, Modifiers};
use crate::debug_ui::{DebugUi, HoveredUnit, PanelData, SimPanel, UnitDisplay, UnitView};
use crate::fx::{DrawnAnchors, FxFrame, FxPlayer};
use crate::fx_sound::{FxSound, apply_mix, play_test_sound};
use crate::hitch::{HitchLog, Lap, SimTotals};
use crate::hud::{Hud, HudStats};
use crate::looks::Looks;
use crate::menu::{Change, Event, Live, Menu, Outcome, Preset};
use crate::menu_look::MenuLook;
use crate::placement_view::{self, GhostFrame};
use crate::population::Population;
use crate::queue_notice::QueueNotice;
use crate::roster::{self, Roster};
use crate::selection::{Gesture, Pointer, Recall, Selection};
use crate::selection_view::{self, FrameGeometry, SelectionView};
use crate::settings::{Settings, Store};
use crate::sidebar::Catalog;
use crate::sim_snapshot::SimSnapshot;
use crate::sim_thread::{SimConfig, SimCounters, SimHandle, interpolation_alpha};
use crate::unit_voice::{
    UnitVoice, UnitVoices, order_units, order_voice, selection_frame, speaker_faction,
};

// The walking speed of the demo's units (`bench_scene::DEMO_SPEED`) lives next to the world's
// configuration there, where the headless twin of the benchmark scene builds the same world.

/// Longest frame time fed to the camera; a stall (window drag, breakpoint)
/// must not make it jump.
const MAX_CAMERA_DT: f64 = 0.25;

/// The keys and the pointer of a frame, which is all the input handlers of the game read: a `Context` needs a window,
/// this does not, so the tests can give a runner a frame of input (WP13.2b).
pub(crate) struct Keys<'a> {
    input: &'a InputState,
    actions: &'a ActionState,
}

impl<'a> Keys<'a> {
    pub(crate) fn new(input: &'a InputState, actions: &'a ActionState) -> Keys<'a> {
        Keys { input, actions }
    }

    fn of(ctx: &'a Context) -> Keys<'a> {
        Keys::new(ctx.input(), ctx.actions())
    }

    fn input(&self) -> &InputState {
        self.input
    }

    fn actions(&self) -> &ActionState {
        self.actions
    }
}

/// Scripted wheel input for `--auto-zoom`: sweeps from the middle out to the
/// whole map and back in toward a fixed cursor position, repeating every 12 s.
fn auto_zoom_notches(elapsed: f64, prev: f64) -> f64 {
    const STEP: f64 = 0.2; // one notch per 0.2 s
    let phase = |t: f64| t % 12.0;
    let fired = |t: f64| (t / STEP).floor();
    // Notches whose time fell into (prev, elapsed].
    let count = fired(elapsed) - fired(prev);
    if count <= 0.0 {
        return 0.0;
    }
    match phase(elapsed) {
        p if p < 4.0 => -count,
        p if (6.0..11.0).contains(&p) => count,
        _ => 0.0,
    }
}

/// Frames ignored in the exit summary (shader and buffer warm-up).
const WARMUP_FRAMES: usize = 30;

/// Fewest samples for which the exit summary prints a p99.
const MIN_P99_SAMPLES: usize = 30;

/// Millisecond samples with average / p99 / max (nearest rank).
#[derive(Default)]
struct Samples(Vec<f64>);

impl Samples {
    fn push(&mut self, d: Duration) {
        self.0.push(d.as_secs_f64() * 1e3);
    }

    fn summary(&self, skip: usize) -> Option<(f64, f64, f64)> {
        let mut v: Vec<f64> = self.0.iter().skip(skip).copied().collect();
        if v.is_empty() {
            return None;
        }
        v.sort_by(f64::total_cmp);
        let avg = v.iter().sum::<f64>() / v.len() as f64;
        let p99 = v[(v.len() * 99).div_ceil(100).max(1) - 1];
        Some((avg, p99, v[v.len() - 1]))
    }

    /// "avg .. p99 .. max .. (n samples)". A p99 over fewer than
    /// [`MIN_P99_SAMPLES`] samples is just the maximum, so it is not printed.
    fn describe(&self, skip: usize) -> String {
        let n = self.0.len().saturating_sub(skip);
        self.summary(skip).map_or_else(
            || "n/a (0 samples)".to_string(),
            |(avg, p99, max)| {
                if n >= MIN_P99_SAMPLES {
                    format!("avg {avg:.3} p99 {p99:.3} max {max:.3} ({n} samples)")
                } else {
                    format!(
                        "avg {avg:.3} max {max:.3} ({n} samples, p99 n/a below {MIN_P99_SAMPLES})"
                    )
                }
            },
        )
    }
}

/// How much bigger than `units.ron` the placeholder shapes are drawn: that
/// file is about a metre (the days of a 1 m cell), a vehicle on a 4 m cell is
/// three to four.
const PLACEHOLDER_SCALE: f32 = 3.0;

/// The placeholder look: `units.ron` at vehicle size.
fn placeholder_style(style: Style) -> Style {
    crate::looks::with_wreck_colour(style.scaled(PLACEHOLDER_SCALE))
}

/// Frames to let the camera settle before a screenshot is taken.
const SHOT_SETTLE_FRAMES: u32 = 20;

/// The screenshots of `--shots`: name, zoom (0 = closest, 1 = whole map), and
/// whether the F1 panels are open in it.
const SHOTS: [(&str, f64, bool); 3] = [
    ("close_up", 0.10, false),
    ("middle", 0.45, true),
    ("whole_map", 1.0, false),
];

/// One frame's GPU pass times: scene, grade, sun shadow, occlusion, composite, bloom (ms).
type PassRow = (f64, f64, f64, f64, f64, f64);

/// State of the benchmark flight.
struct BenchRun {
    opts: BenchOptions,
    rec: Recorder,
    /// Frames rendered so far, warm-up included.
    frame: u32,
    /// When the measured flight began.
    flight_start: Option<Instant>,
    /// The report has been written; the runner is leaving.
    done: bool,
    /// Why there are no GPU times, if there are none.
    gpu_note: Option<String>,
    gpu_enabled: bool,
    /// GPU milliseconds of the scene pass and the grade pass of every measured frame (WP11.11a),
    /// printed at the end; the report file has the frame total only.
    passes: Vec<PassRow>,
    /// For every entry of `passes`, the ground decal instances that frame drew (WP11.11e).
    pass_decals: Vec<u32>,
    /// The decal instances drawn by each frame, by the frame number the GPU timer reports it under.
    decals_by_frame: std::collections::BTreeMap<u64, u32>,
    /// For every entry of `passes`, the soft smoke puffs that frame drew (WP11.11f), and by frame number.
    pass_smoke: Vec<u32>,
    smoke_by_frame: std::collections::BTreeMap<u64, u32>,
    allocs_seen: u64,
    /// The sim thread's counters when the warm-up ended: the report's sim
    /// numbers cover the measured flight only.
    sim_base: SimCounters,
}

/// State of the `--shots` run.
struct ShotRun {
    dir: PathBuf,
    /// Name, zoom and panels of every shot: [`SHOTS`], or the zooms of `--shots-zooms`.
    steps: Vec<(String, f64, bool)>,
    /// Index into `steps`.
    step: usize,
    settled: u32,
    requested: bool,
}

/// The sim thread of the game: its own clock, held until the window exists; with `--record` it keeps
/// every command with the tick it ran at (WP1.16a).
fn sim_config(options: &Options) -> SimConfig {
    SimConfig {
        start_paused: true,
        extra_tick_time: options.sim_delay,
        record_commands: options.record.is_some(),
        ..SimConfig::realtime()
    }
}

/// The sim thread of the scene `options` describes, from the base `sim` (the game's [`sim_config`] or a test's
/// manual one): a match that no `--replay` feeds can be saved, so it keeps the full command log
/// (WP13.1e-2, [`SimConfig::saves`]); every other scene keeps what `sim` says and refuses a save. So does a match
/// with `--waves` (WP11.20w-1): its log does not hold the waves, so its file would play another match.
fn scene_sim_config(sim: &SimConfig, options: &Options) -> SimConfig {
    SimConfig {
        saves: options.scene == Scene::Match && options.replay.is_none() && options.waves.is_none(),
        // The viewer's controls (speed, hold, step, jump, whose fog) are for a replay alone (WP13.2b).
        speed_control: options.replay.is_some(),
        reveal: options.reveal,
        ..sim.clone()
    }
}

/// Whether the announcer is watched and heard this frame: in a match, and not while a replay keeps it quiet
/// ([`Runner::announcer_quiet`], WP13.2b).
fn announcer_runs(is_match: bool, quiet: bool) -> bool {
    is_match && !quiet
}

/// The deaths to hand the animations with a snapshot: all of them, or none when the snapshot is the tick the picture
/// has already, seen through another player's eyes (WP13.2b).
fn deaths_for_feed<T>(view_only: bool, deaths: &[T]) -> &[T] {
    if view_only { &[] } else { deaths }
}

pub struct Runner {
    started: Option<Instant>,
    report_at: Instant,
    /// Sim ticks seen in the last second (the difference of snapshot ticks).
    ticks: u32,
    frames: u32,
    exit_after: Option<Duration>,
    /// When the first frame was begun: with `--gpu-times`, `--exit-after` counts from here, so that the loading does
    /// not eat the samples (WP11.20w-1).
    first_frame: Option<Instant>,
    renderer: Option<Renderer>,
    /// The strategic icons (WP3.6), read from `assets/icons` at start and
    /// uploaded once when the renderer exists.
    icons: IconAtlas,
    audio: Option<AudioSystem>,
    /// Why the last sound-browser play failed (shown in the browser).
    ra_play_error: Option<String>,
    camera: Camera,
    /// What the picture does with the zoom: the icon overlay band and the far-zoom
    /// model scale (`assets/config/camera.ron`).
    zoom_bands: sf_render::ZoomBands,
    /// The strategic icons over the far zoom: on by default, `ToggleIcons` (K)
    /// switches them; off = models only at every zoom.
    icons_on: bool,
    hud: Hud,
    /// Sim ticks seen in the second before the last one: the speed a replay really runs at (WP13.2b).
    ticks_shown: u32,
    map: Map,
    /// The terrain as a ground: camera picking, units and sounds stand on it.
    ground: Arc<TerrainGround>,
    lod: LodConfig,
    /// The simulation's thread (WP1.15): commands go in, snapshots come out.
    sim: SimHandle,
    /// The newest snapshot of the sim, taken at the top of every frame; what
    /// everything on the main thread reads instead of a world.
    snap: Arc<SimSnapshot>,
    /// The cell grid overlay's map (WP2.4), until the renderer takes it.
    cell_layer: Option<sf_render::cell_overlay::CellLayer>,
    /// The tick whose occupancy the overlay shows; `None` while it is off,
    /// so switching it on refreshes it.
    cells_tick: Option<sf_sim::Tick>,
    /// The fill levels of the ore the picture shows (WP7.1).
    ore_view: crate::ore_view::OreView,
    /// The structures of the other side last seen, drawn while their cells are fog (WP8.3).
    ghosts: crate::fog_view::GhostBook,
    /// The map props and what was last seen of each (WP11.14i); empty in a world without props.
    props: crate::prop_view::PropBook,
    /// The rock outcrops of the map (WP11.20d-2).
    dress: crate::ground_dress::DressBook,
    /// The bed of the water while it lies lower than the land ([`crate::bridge_view::lay_water`], WP11.19c): made with the scene, and the one the ground
    /// is drawn with. `None`: level water or none, and no kit on the bridges.
    bed: Option<Arc<sf_render::water_bed::WaterBed>>,
    /// The sides, posts and floats of the bridges of the map (WP11.19c).
    bridges: crate::bridge_view::BridgeBook,
    /// Which clip each skinned unit plays (WP11.7e-2); does nothing while no model is skinned.
    anims: crate::anim_book::AnimBook,
    /// Which barrels are sliding back after a shot (WP11.8b).
    recoils: crate::recoil::Recoils,
    /// How far each unit's running gear has run (WP11.11o).
    gear: crate::gear_book::GearBook,
    /// The fog version the terrain and the minimap show (WP8.3, WP8.4): uploaded only when it changes.
    fog_applied: crate::fog_view::FogApplied,
    /// When the last snapshot that showed the sim behind its clock arrived:
    /// the F1 panel keeps saying "sim behind" for a second after.
    behind_seen: Option<Instant>,
    instancer: Instancer,
    /// Muzzle flashes, hits, explosions, smoke and tracers (WP5.6a): fed by the sim thread's event queue,
    /// drawn in one call after the units.
    fx: FxPlayer,
    /// The mission's messages and camera moves (WP10.3a): the texts and zones of the mission and the panel.
    mission: crate::mission_notes::MissionView,
    /// The sounds of the fight (WP11.3), played from the events `fx` showed.
    fx_sound: FxSound,
    /// The replies of the player's own units to selecting and ordering (WP11.2).
    unit_voices: UnitVoices,
    /// The status announcements of the base (WP11.2c).
    announcer: Announcer,
    /// The alert the HUD shows of what the announcer was told (WP11.17m-2).
    alerts: crate::alerts::AlertBoard,
    /// The last music load printed (WP11.4), so it is printed once.
    music_load_logged: Option<sf_audio::MusicLoad>,
    /// The glTF models the units are drawn with, after the placeholders.
    pack: Option<LoadedPack>,
    /// How an entity is drawn (and named in the F1 panel).
    looks: Looks,
    buildings: u32,
    /// Map size in sim cells (B12): what the sim was created with.
    cells: (u32, u32),
    units: u32,
    /// Units of the armed skirmish the scene adds to the crowd (`--fight`, WP5.6b); zero without one.
    skirmish_units: u32,
    /// Latest instancing and draw counters, for the once-a-second line.
    stats: InstanceStats,
    terrain: TerrainStats,
    draw_calls: u32,
    frame_ms: Samples,
    build_ms: Samples,
    pick_ms: Samples,
    upload_ms: Samples,
    /// Recording, submitting and presenting the frame (waiting for the
    /// swap chain included).
    render_ms: Samples,
    /// Converting and bucketing a new snapshot for the instancer, per
    /// snapshot (this used to be the whole tick; the sim runs elsewhere now).
    tick_ms: Samples,
    /// The fog uploads to the minimap (WP1.16a): how long each took, in `sync_fog`.
    fog_ms: Samples,
    last_frame: Option<Instant>,
    /// The hitch log (WP1.16a, `docs/rules/hitch_log.md`): every frame over 50 ms with its parts, and the
    /// totals of the play. Belongs to the window, not to a scene.
    hitch: HitchLog,
    /// Games the command record (`--record`) already wrote because a restart ended them.
    record_restarts: u32,
    /// The replay the game plays (`--replay`, WP13.2a): the sim thread feeds its log, the runner only watches
    /// for the verdict. Part of the scene (`replace_scene`).
    replay: Option<replay::Replay>,
    auto_zoom: bool,
    /// The unit under the cursor in the last frame, highlighted in the
    /// picture and named in the F1 panel; a click selects it.
    hovered: Option<Pick>,
    /// Model/icon state of the last frame, for the F1 panel.
    unit_view: UnitView,
    /// `--hover x,y`: pretend the cursor is here (pixels), for screenshots
    /// taken without a mouse.
    hover_at: Option<(f32, f32)>,
    /// F1 panels (hidden by default).
    debug: DebugUi,
    /// Window size in pixels, to rebuild the camera when its tunables change.
    viewport: (u32, u32),
    /// Where a match opens (metres, the local player's base) until the first frame puts it in the
    /// middle of the play rectangle, not of the window (WP11.17i part two). `None` for `--focus`, a
    /// loaded game's saved camera and the scenes without a base: those stay exact.
    opening: Option<DVec2>,
    /// What the command line asked for.
    options: Options,
    bench: Option<BenchRun>,
    shots: Option<ShotRun>,
    /// The sim thread's total step time (microseconds) at the last frame: the
    /// bench's `sim_ms` per frame is the difference.
    sim_micros_seen: u64,
    /// The selected units, the inspected one and the control groups (WP3.3):
    /// presentation state that only ever produces orders.
    selection: Selection,
    /// The select button's click and drag recogniser.
    pointer: Pointer,
    /// Rings, health bars and the drag rectangle.
    selection_view: SelectionView,
    /// Scratch for what a drag rectangle or a double-click finds.
    hits: Vec<UnitId>,
    /// What is under the mouse this frame: the entity, the ground point and
    /// the screen edges (WP3.5). One value feeds both the cursor and the
    /// right-click, so they cannot disagree.
    hover: Hover,
    /// The cursor the mouse showed in the last frame.
    cursor_kind: CursorKind,
    /// The software cursors; `None` in the crowd scene (the engine demo and
    /// its benchmark show no game cursor) and when the pictures could not be
    /// read (the operating system's cursor stays).
    cursor_art: Option<CursorArt>,
    /// The structure chosen to build, if one is (WP6.2, [`crate::build_mode`]).
    build: BuildMode,
    /// The Repair or Sell mode of the sidebar, if one is on (WP6.6, [`crate::repair_mode`]).
    tool: Option<crate::repair_mode::ToolMode>,
    /// What the next click on the field is for, after a command button that needs a target (WP11.17m-5,
    /// [`crate::command_bar`]).
    aim: Option<Aiming>,
    /// The command button without a target that was clicked this frame: its key's handler takes it.
    command: Option<CommandButton>,
    /// What the sidebar offers (WP11.1); `None` in the scenes without a sidebar.
    catalog: Option<Catalog>,
    /// Which of the units the selected factory offers the queue key adds (WP6.5); wraps.
    produce_pick: usize,
    /// The selection the sidebar last followed to a factory's tab (WP6.9).
    tab_follow: crate::sidebar::TabFollow,
    /// How many refused builds the console has been told about.
    rejected_seen: u64,
    /// The last refused build in words, and when, for the line in the notice strip.
    refusal: Option<(String, Instant)>,
    /// The line about a refused queue command (WP11.2e).
    queue_notice: QueueNotice,
    /// The operating system's cursor is hidden right now (only ever while
    /// the software cursor is drawn).
    os_cursor_hidden: bool,
    /// The menus (WP11.5a, [`crate::menu`]) and the player's settings they change. While one is open the
    /// game behind it gets no input and the sim is held.
    /// The staged scene behind the start menu (WP11.17d).
    stage: stage::Stage,
    menu: Menu,
    /// Where the settings are written when they change.
    store: Store,
    /// How the sim thread is made, kept so that a restart makes the very same one.
    sim_config: SimConfig,
    /// The sim thread was made and never started: the start menu stands over a scene nobody played.
    pristine: bool,
    /// How far the set-up of the renderer is (WP11.11v): no game runs and no scene is drawn before the ground can be.
    start: ground_start::Start,
    /// The menus work in this scene: the sandbox and the match, not the crowd or a benchmark, where
    /// Esc still ends the program.
    menus: bool,
    /// `--menu NAME`: open it once the sim has reached `--shots-tick` (for screenshots).
    pending_menu: Option<Preset>,
    /// The save `--save-at TICK FILE` asked the sim thread for, and the file it goes to (WP13.1e-3); the
    /// answer is taken in [`Runner::poll_save`].
    pending_save: Option<(crate::sim_thread::SaveRequest, PathBuf)>,
    /// Who this game is in a save file (WP13.1e-3, section `I`); `None` for a scene that cannot be saved.
    save_identity: Option<sf_headless::savefile::Identity>,
    /// Where the quick save and the autosaves go (WP13.3a); `None` with no settings file (the benchmark, the
    /// demo): nothing can be saved there.
    saves: Option<crate::quick_save::SaveFiles>,
    /// When the next autosave is due, in sim ticks (WP13.3a). Shell: counted again for each new game.
    autosave: crate::quick_save::Autosave,
    /// Quick saves and autosaves the sim thread has not answered yet (WP13.3a); they belong to its thread.
    pending_files: Vec<quick_save::PendingFile>,
    /// The thread that puts the files of saves on the disk (WP13.3b-3). Shell: it is the runner's, not the
    /// scene's; a scene change waits for it ([`Runner::finish_writes`]).
    writer: writer::SaveWriter,
    /// Writes that ended and are not told yet: `poll_save` takes the `--save-at` ones, `poll_files` the rest.
    landed: Vec<writer::Written>,
    /// How many saves asked for were dropped, unwritten, because their game ended (WP13.3a). Shell: only counted.
    dropped_files: usize,
    /// How many times the load list read the saves folder (WP13.3b-1): once when it opens and once after a
    /// delete, never per frame. The tests read it.
    list_reads: usize,
    /// The first frame that showed this match's result has asked for `last_match.sfsg` (WP13.2c); once per match.
    last_match_asked: bool,
    /// How far the end of a campaign mission is (WP12.8-6); of the scene, like the flag above.
    mission_end: campaign::EndStage,
    /// The campaign and the player's progress in it (WP12.8-6). Of the program.
    campaign: campaign::CampaignHost,
    /// The briefing that plays before a mission (WP12.8-7). Of the program.
    briefing: briefing::BriefingHost,
    /// The line about the last save or load and when it was said (WP13.3a, [`Runner::notice_line`]).
    notice: Option<(String, Instant)>,
    /// Set when the renderer could not start or a frame failed; `main` then
    /// exits with a non-zero code.
    failed: Arc<AtomicBool>,
    /// The photo tiles last handed to the renderer for a scene (`--terrain-photo`, WP11.10-0);
    /// `None` when none were (the default game). Kept so the runner tests can see the decision.
    terrain_photo: Option<sf_render::terrain_photo::PhotoSet>,
    /// The splat tiles last handed to the renderer for a scene (`--splat`, WP11.11j1).
    terrain_splat: Option<sf_render::terrain_splat::SplatSet>,
    /// The grass tufts last handed to the renderer for a scene (`--tufts`, WP11.11j2).
    terrain_tufts: Option<sf_render::tufts::TuftSet>,
    /// The moving water last handed to the renderer for a scene (`--water`, WP11.19a).
    terrain_water: Option<sf_render::water::WaterLook>,
    /// The colour grade in force and its file (WP11.11a); presentation only.
    grade: crate::grade_state::GradeState,
    reload_looks: crate::look_reload::Looks,
    pending_looks: Vec<(crate::look_reload::Target, std::path::PathBuf)>,
    /// The frame's debug gizmo lines (WP1.18, `docs/rules/debug_gizmos.md`): cleared and refilled
    /// every frame the panel's toggles ask for them.
    gizmos: sf_render::gizmo::Gizmos,
    /// Whether the gizmos were filled last frame, so the frame every toggle turns off still sends an
    /// empty list once (`Renderer::set_gizmos`, so the picture goes back to bit-identical).
    gizmos_were_active: bool,
    /// The light in force and its file (WP11.11b); presentation only.
    light: crate::light_state::LightState,
    /// The sun shadow map is on (WP11.11c): `--shadows`, switched by the F1 panel.
    sun_shadows: bool,
    /// Samples a pixel of the scene pass (WP11.11d): `--msaa`, switched by the F1 panel.
    msaa: u32,
    /// The ground decals (WP11.11e): aprons, scorch marks, craters, tracks; presentation only.
    decals: crate::decal_feed::DecalFeed,
    /// The ground worn by use (WP11.18c2); presentation only. It writes nothing while the splat is off.
    wear: crate::wear_feed::WearFeed,
    /// Why the decal atlas is the placeholder, said once at the start (WP11.11e).
    decal_note: Option<String>,
    /// `--decals-full` laid its tracks already (a benchmark switch, WP11.11e).
    decals_filled: bool,
    /// `--fx-full` (a benchmark switch, WP11.11q1b).
    fx_load: crate::fx_load::FxLoad,
    /// The atlas of the effect sprites (WP11.11q1c); `None` with `--sprites off`, or when it cannot be read or drawn: the
    /// fight is then puffs and discs.
    sprite_sheet: Option<sf_render::sprite::SpriteSheet>,
    /// The soft smoke (WP11.11f): the look and the flipbook while it is on (`--smoke off` or `enabled:
    /// false` in the look: `None`, and the smoke is flat discs).
    smoke: Option<(sf_data::smoke_look::SmokeLook, sf_render::smoke::Flipbook)>,
    /// Why the flipbook is the placeholder, said once at the start.
    smoke_note: Option<String>,
    /// `--grade` named a preset: the light no longer chooses the grade.
    grade_pinned: bool,
    /// GPU time of the newest finished frame, for the F1 panel (WP11.11a).
    gpu_passes: Option<sf_render::PassTimes>,
    /// The GPU time of every frame that came back, for the exit summary (`--gpu-times`).
    gpu_ms: Samples,
    /// Of those, the sun shadow pass and the scene pass alone (WP11.20w-1).
    gpu_shadow_ms: Samples,
    gpu_scene_ms: Samples,
}

/// The light and the grade the game starts with (WP11.11b): the light is the preset `--light` names, or the
/// match file's (`light`), or the shipped file's `active` one; the grade is the one that light names, unless `--grade`
/// names a preset. A name that is not there is reported and the shipped default used.
fn start_look(
    options: &Options,
) -> (
    crate::grade_state::GradeState,
    crate::light_state::LightState,
) {
    let mut grade = crate::grade_state::GradeState::embedded();
    let mission_light = options.match_file.as_ref().and_then(|named| {
        let assets = sf_engine::AssetRoot::resolve().root().to_path_buf();
        crate::matchplay::load(&crate::matchplay::file_path(named.as_deref(), &assets))
            .ok()
            .and_then(|def| def.light)
    });
    // `--light` wins over the match file, which wins over the file's `active`.
    let named = options.light.clone().or(mission_light);
    let light = crate::light_state::LightState::embedded(named.as_deref()).unwrap_or_else(|e| {
        eprintln!("sf_game: {e}; using the active light");
        crate::light_state::LightState::embedded(None).expect("the active preset exists")
    });
    if !grade.choose(light.grade_name()) {
        eprintln!(
            "sf_game: the light \"{}\" names the grade \"{}\", which is not in grade_look.ron",
            light.name(),
            light.grade_name()
        );
    }
    if let Some(name) = &options.grade
        && !grade.choose(name)
    {
        eprintln!("sf_game: --grade {name}: no such preset in grade_look.ron");
    }
    (grade, light)
}

/// Take the light of `fresh` (a new match's) and, unless `--grade` pinned the grade, the grade that goes
/// with it. `true` when the light changed.
fn follow_light(
    light: &mut crate::light_state::LightState,
    grade: &mut crate::grade_state::GradeState,
    grade_pinned: bool,
    fresh: &crate::light_state::LightState,
) -> bool {
    if !light.follow(fresh.name()) {
        return false;
    }
    if !grade_pinned {
        grade.choose(light.grade_name());
    }
    true
}

/// Startup laps (WP0.114e): with `SF_LAPS` set, one stderr line `lap <what> <ms>` for a step of making a
/// runner; with `SF_GPU_TRACE` the same step stands in the trace of the start (WP11.11v). Reads the clock, never the
/// sim; off by default.
fn lap(what: &str, since: Instant) {
    if std::env::var_os("SF_LAPS").is_some() {
        eprintln!("lap {what} {:.1} ms", since.elapsed().as_secs_f64() * 1e3);
    }
    sf_render::trace_lap(what, since);
}

/// The map of the options: a directory, or a generated square of cells.
pub fn make_map(options: &Options) -> Result<Map, String> {
    let began = Instant::now();
    let map = make_map_inner(options);
    lap("make_map", began);
    map
}

fn make_map_inner(options: &Options) -> Result<Map, String> {
    // A match brings its own map (WP7.6): the file names it.
    if let Some(named) = &options.match_file {
        if options.map_dir.is_some() {
            eprintln!("sf_game: --map is ignored with --match: the match file names its map");
        }
        let assets = sf_engine::AssetRoot::resolve().root().to_path_buf();
        let def = crate::matchplay::load(&crate::matchplay::file_path(named.as_deref(), &assets))?;
        let dir = crate::matchplay::map_dir(&def, &assets);
        return Map::load(&dir).map_err(|e| format!("cannot load map {}: {e}", dir.display()));
    }
    match &options.map_dir {
        Some(dir) => {
            Map::load(std::path::Path::new(dir)).map_err(|e| format!("cannot load map {dir}: {e}"))
        }
        None => {
            let started = Instant::now();
            let map = generate_cells(options.map_cells, options.map_cells, 1);
            println!(
                "map: generated {0}x{0} cells = {1}x{1} m in {2:.0} ms",
                options.map_cells,
                map.width(),
                started.elapsed().as_secs_f64() * 1e3
            );
            Ok(map)
        }
    }
}

impl Runner {
    pub fn new(
        options: Options,
        map: Map,
        lod: LodConfig,
        pack: Option<LoadedPack>,
        failed: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        // The clock is held until the window and the renderer exist (`on_start`).
        let sim = sim_config(&options);
        Self::with_sim(options, map, lod, pack, failed, sim)
    }

    /// Like [`Runner::new`] with the sim thread made as `sim` says (the tests step it by hand).
    pub fn with_sim(
        options: Options,
        map: Map,
        lod: LodConfig,
        pack: Option<LoadedPack>,
        failed: Arc<AtomicBool>,
        sim_config: SimConfig,
    ) -> Result<Self, String> {
        let mut pack = pack;
        Self::build(options, map, lod, &mut pack, failed, sim_config)
    }

    /// [`Runner::with_sim`], taking the pack out of `pack` only once the runner is made: a scene that cannot be
    /// built (a refused load, WP13.1e-3) leaves it where it was.
    fn build(
        options: Options,
        map: Map,
        lod: LodConfig,
        pack_slot: &mut Option<LoadedPack>,
        failed: Arc<AtomicBool>,
        sim_config: SimConfig,
    ) -> Result<Self, String> {
        let pack = pack_slot.as_ref();
        let now = Instant::now();
        // B12: the sim counts cells, the map and everything drawn metres.
        let cells = map.size_in_cells();
        let config = crate::bench_scene::world_config(cells);
        // WP2.1: the map's terrain types go to the sim (open ground if it has
        // no terrain layer; a layer the sim refuses stops the start); nothing
        // is drawn from them yet (WP2.2 to WP2.4).
        let began = Instant::now();
        let world = crate::playfield::make_world(config, &map)?;
        lap("make_world", began);
        let style = placeholder_style(Style::embedded());
        let began = Instant::now();
        let icons = load_icons();
        lap("load_icons", began);
        let began = Instant::now();
        let start = match options.scene {
            // The crowd with an armed skirmish (`--fight`, the combat benchmark of M0c) or the plain crowd.
            Scene::Crowd if options.fight => {
                fight_scene(world, &options, pack, &style, &icons, cells)
            }
            Scene::Crowd => crowd_scene(world, &options, pack, cells),
            Scene::Sandbox => sandbox_scene(world, &options, &style, &icons, cells),
            Scene::Match => match_scene(world, &options, &style, &icons, cells)?,
        };
        lap("scene (defs and roster inside)", began);
        let SceneStart {
            world,
            looks,
            units,
            buildings,
            skirmish_units,
            mut build,
            focus,
            catalog,
            ais,
            identity: save_identity,
            restored,
            replay: replay_loaded,
            mission,
            dressing,
        } = start;
        if let Some(role) = &options.build
            && !build.choose(role)
        {
            eprintln!("sf_game: --build {role}: the local faction does not build that");
        }
        if let Some((x, y)) = options.build_at {
            build.pin(sf_sim::Cell::new(x, y));
        }
        let cell_layer = crate::cell_overlay::layer_for(&world)
            .map_err(|e| eprintln!("sf_game: no cell grid overlay: {e}"))
            .ok();
        // From here on the world belongs to the sim thread. Its clock stays
        // held until the window and the renderer exist (`on_start`), so the
        // units do not wander off while the GPU starts.
        // A loaded game (WP13.1e-3) goes on from its save: the thread's log starts with the save's.
        let (feed, replay) = match replay_loaded {
            Some(r) => (Some(r.feed), Some(r.replay)),
            None => (None, None),
        };
        let scene_config = SimConfig {
            feed,
            ..scene_sim_config(&sim_config, &options)
        };
        let began = Instant::now();
        let (sim, host) = match restored {
            Some(r) => (
                SimHandle::spawn_restored(world, scene_config, ais, r.log),
                Some(r.host),
            ),
            None => (SimHandle::spawn_with_ais(world, scene_config, ais), None),
        };
        let sim = sim.map_err(|e| format!("cannot start the simulation thread: {e}"))?;
        lap("sim thread", began);
        let began = Instant::now();
        let snap = sim.latest();
        let snap_over = snap.match_result().is_some();
        // The walk of every model is planted at the stride speed of its own file.
        let anims = crate::anim_book::new_book(looks.roster(), sim.period().as_secs_f64());
        // `--save-at TICK FILE`: asked before the first tick runs, answered at the save point of that tick.
        let pending_save = options
            .save_at
            .as_ref()
            .map(|(tick, path)| (sim.request_save_at(sf_sim::Tick(*tick)), path.clone()));

        let map_metres = (map.width() as f32, map.height() as f32);
        crate::palette::remember_standard(&style);
        let mut instancer = Instancer::new(style.clone(), map_metres);
        apply_looks(&mut instancer, &looks, pack, style);
        if pack.is_some() || looks.roster().is_some_and(|r| r.pack().is_some()) {
            instancer.set_aim(Some([0.5 * map_metres.0, 0.5 * map_metres.1]));
        }
        // The map props (WP11.14i): the whole table once, as the sim thread was made with it.
        let mut props = crate::prop_view::PropBook::new();
        props.set_scrub(&dressing.scrub);
        props.set_ruins(&dressing.ruins);
        take_props(&sim, &mut props);
        props.update(&snap, &looks);
        let mut dress = crate::ground_dress::DressBook::new(&map, scene_dress(&options));
        add_dress(&mut dress, &mut instancer);
        if let Some(roster) = looks.roster() {
            dress.set_reeds(roster, &map, &dressing.ditches);
        }
        // The water lies lower when the ground will be drawn with it (`terrain_sets`).
        let laying = Instant::now();
        let (bed, mut bridges) = crate::bridge_view::lay_water(
            &map,
            terrain_water_look(&options, options.splat && !options.terrain_photo).as_ref(),
            &mut instancer,
            &dressing.ditches,
            sf_engine::AssetRoot::resolve().root(),
        );
        // The deck of a bridge over a dry ditch crosses it; the simulation has its own heights.
        let map = bridges.level(map, &dressing.ditches);
        lap("the bed of the water and the bridges", laying);
        bridges.update(&snap);
        // Waits for the list, made meanwhile on a thread of its own.
        let placing = Instant::now();
        dress.update(&snap);
        lap("the wait for the outcrops", placing);
        instancer.update_tick(
            motions_of(&looks, &snap)
                .chain(props.motions().iter().copied())
                .chain(dress.motions().iter().copied())
                .chain(bridges.motions().iter().copied()),
        );
        let camera_settings = sf_render::CameraSettings::embedded();
        let ground = Arc::new(TerrainGround::with_water(&map, bed.as_deref()));
        instancer.set_height_range(ground.min_height() as f32, ground.max_height() as f32);
        let camera_config = camera_settings
            .camera_config(DVec2::new(f64::from(map.width()), f64::from(map.height())));
        let mut camera = Camera::new(camera_config, 1280, 720);
        camera.set_ground(ground.clone());
        let bench = options.bench.clone().map(|opts| BenchRun {
            opts,
            rec: Recorder::default(),
            frame: 0,
            flight_start: None,
            done: false,
            gpu_note: None,
            gpu_enabled: false,
            passes: Vec::new(),
            pass_decals: Vec::new(),
            decals_by_frame: std::collections::BTreeMap::new(),
            pass_smoke: Vec::new(),
            smoke_by_frame: std::collections::BTreeMap::new(),
            allocs_seen: 0,
            sim_base: SimCounters::default(),
        });
        let shots = options.shots.clone().map(|dir| ShotRun {
            dir,
            steps: match &options.shots_zooms {
                Some(zooms) => zooms
                    .iter()
                    .map(|z| (format!("zoom_{z}"), *z, false))
                    .collect(),
                None => SHOTS
                    .iter()
                    .map(|&(n, z, p)| (n.to_string(), z, p))
                    .collect(),
            },
            step: 0,
            settled: 0,
            requested: false,
        });
        let mut debug = DebugUi::new(camera_config);
        debug.set_visible(options.panels);
        debug.state.grid = options.grid;
        debug.state.fog = options.fog;
        debug.state.lod_tint = options.lod_tint;
        debug.state.unit_display = options.unit_display;
        // A loaded game looks where the player looked when it was saved (WP13.1e-3); `--zoom` and `--focus`
        // still win, for screenshots.
        let saved_camera = host.as_ref().map(|h| h.camera);
        if let Some(zoom) = options.zoom.or(saved_camera.map(|c| c.zoom)) {
            camera.set_zoom(zoom);
        }
        // A match opens on the local player's base unless told where to look (WP7.6). The first frame
        // puts the base in the middle of the play rectangle (`opening`).
        if let Some((x, z)) = options.focus.or(saved_camera.map(|c| c.focus)).or(focus) {
            camera.set_focus(DVec2::new(x, z));
        }
        let opening = match (options.focus, saved_camera) {
            (None, None) => focus.map(|(x, z)| DVec2::new(x, z)),
            _ => None,
        };
        // A loaded game remembers the ghosts it had; a new one none.
        let loaded = host.is_some();
        let ghosts = host.map_or_else(crate::fog_view::GhostBook::new, |h| {
            crate::fog_view::GhostBook::restored(h.ghosts)
        });
        let assets_root = sf_engine::AssetRoot::resolve().root().to_path_buf();
        let reload_looks = crate::look_reload::Looks::embedded();
        let gizmos = sf_render::gizmo::Gizmos::new(reload_looks.gizmos.gizmos.max_lines as usize);
        let loading = Instant::now();
        let decals = Self::make_decals(&reload_looks.decal, &options, &assets_root);
        let wear = Self::make_wear(&reload_looks.decal.wear, &map, &dressing);
        let (smoke, smoke_note) = Self::make_smoke(&reload_looks.smoke, &options, &assets_root);
        lap("decals, wear, smoke of the runner", loading);
        let loading = Instant::now();
        let sprite_sheet = Self::make_sprites(&options, &assets_root);
        lap("effect sprites", loading);
        let loading = Instant::now();
        let mut hud = Hud::new(&assets_root);
        lap("Hud::new", loading);
        let loading = Instant::now();
        hud.set_hidden(options.no_hud);
        // The game cursor belongs to the sandbox, the scene with selection and
        // orders; the benchmark and the engine demo's crowd show none.
        let cursor_art = (matches!(options.scene, Scene::Sandbox | Scene::Match)
            && options.bench.is_none())
        .then(|| CursorArt::load(&mut hud, &assets_root.join("ui/cursors")))
        .and_then(|loaded| {
            loaded
                .map_err(|e| eprintln!("sf_game: cursors: {e}; keeping the system cursor"))
                .ok()
        });
        lap("cursors", loading);
        // The menus (WP11.5a) belong to the scenes a player plays. The start menu stands over the
        // scene it was started with, which is held until a choice is made.
        let menus = ground_start::has_menus(&options);
        let shipped = sf_engine::Bindings::load(&assets_root.join("config/input.ron"))
            .unwrap_or_else(|_| sf_engine::Bindings::builtin());
        let mut menu = Menu::new(Settings::default(), shipped);
        if ground_start::opens_on_menu(&options) {
            menu.open_start();
        }
        let pending_menu = options.open_menu.filter(|p| menus && *p != Preset::Start);
        let look = start_look(&options);
        let mut runner = Self {
            started: None,
            report_at: now + Duration::from_secs(1),
            ticks: 0,
            frames: 0,
            exit_after: options.exit_after,
            first_frame: None,
            renderer: None,
            icons,
            audio: None,
            ra_play_error: None,
            camera,
            zoom_bands: camera_settings.zoom,
            icons_on: true,
            hud,
            ticks_shown: 0,
            map,
            ground,
            lod,
            sim,
            snap,
            cell_layer,
            cells_tick: None,
            ore_view: crate::ore_view::OreView::new(
                &sf_render::terrain_look::TerrainLooks::embedded(),
            ),
            ghosts,
            props,
            dress,
            bed,
            bridges,
            anims,
            recoils: crate::recoil::Recoils::embedded(),
            gear: crate::gear_book::GearBook::with_switch(options.gear),
            terrain_photo: None,
            terrain_splat: None,
            terrain_tufts: None,
            terrain_water: None,
            grade: look.0,
            reload_looks,
            pending_looks: Vec::new(),
            gizmos,
            gizmos_were_active: false,
            light: look.1,
            sun_shadows: options.shadows,
            msaa: options.msaa,
            decals: decals.0,
            wear,
            decal_note: decals.1,
            decals_filled: false,
            fx_load: Default::default(),
            fx: Self::make_fx(smoke.as_ref(), sprite_sheet.as_ref()),
            sprite_sheet,
            smoke,
            smoke_note,
            grade_pinned: options.grade.is_some(),
            gpu_passes: None,
            gpu_ms: Samples::default(),
            gpu_shadow_ms: Samples::default(),
            gpu_scene_ms: Samples::default(),
            fog_applied: crate::fog_view::FogApplied::default(),
            behind_seen: None,
            instancer,
            mission: crate::mission_notes::MissionView::new(mission),
            fx_sound: FxSound::new(&AudioConfig::embedded()),
            unit_voices: UnitVoices::new(AudioConfig::embedded().voices),
            announcer: Announcer::new(AudioConfig::embedded().announce),
            alerts: crate::alerts::AlertBoard::default(),
            music_load_logged: None,
            pack: pack_slot.take(),
            looks,
            buildings,
            cells,
            units,
            skirmish_units,
            stats: InstanceStats::default(),
            terrain: TerrainStats::default(),
            draw_calls: 0,
            frame_ms: Samples::default(),
            build_ms: Samples::default(),
            pick_ms: Samples::default(),
            upload_ms: Samples::default(),
            render_ms: Samples::default(),
            tick_ms: Samples::default(),
            fog_ms: Samples::default(),
            last_frame: None,
            hitch: HitchLog::new(now),
            record_restarts: 0,
            replay,
            auto_zoom: options.auto_zoom,
            hovered: None,
            unit_view: UnitView::default(),
            hover_at: options.hover,
            debug,
            viewport: (1280, 720),
            opening,
            options,
            bench,
            shots,
            sim_micros_seen: 0,
            selection: Selection::new(commands::LOCAL_PLAYER),
            pointer: Pointer::default(),
            selection_view: SelectionView::default(),
            hits: Vec::new(),
            hover: Hover::default(),
            cursor_kind: CursorKind::Select,
            cursor_art,
            os_cursor_hidden: false,
            build,
            tool: None,
            aim: None,
            command: None,
            catalog,
            rejected_seen: 0,
            produce_pick: 0,
            tab_follow: crate::sidebar::TabFollow::default(),
            refusal: None,
            queue_notice: QueueNotice::default(),
            menu,
            stage: stage::Stage::default(),
            store: Store::new(None),
            sim_config,
            // A loaded game is not the scene's start: the start menu never reuses it for a new game.
            pristine: !loaded,
            start: ground_start::Start::done(),
            menus,
            pending_menu,
            pending_save,
            save_identity,
            saves: None,
            autosave: crate::quick_save::Autosave::new(0, 0),
            pending_files: Vec::new(),
            writer: writer::SaveWriter::new(),
            landed: Vec::new(),
            dropped_files: 0,
            list_reads: 0,
            // A game loaded already finished (the last match's file) has had its result before: no second file.
            last_match_asked: loaded && snap_over,
            // Nor a second result of its mission: the banner says how it ended.
            mission_end: if loaded && snap_over {
                campaign::EndStage::Other
            } else {
                campaign::EndStage::Playing
            },
            campaign: campaign::CampaignHost::shipped(),
            briefing: Default::default(),
            notice: None,
            failed,
        };
        // A loaded game's announcer has no settle window (WP13.1e-3); `on_start` makes it again the same way.
        runner.reset_announcer();
        lap("rest of build (after sim thread)", began);
        Ok(runner)
    }

    /// The player's settings and where they are kept (WP11.5a). `Runner::new` starts with the
    /// defaults and keeps nothing; `sf_game::run` reads the file first, because the window and the
    /// present mode depend on it.
    pub fn set_settings(&mut self, settings: Settings, store: Store) {
        self.menu.set_settings(settings);
        // The saved games lie beside the settings file (WP13.3a).
        self.saves = store
            .path()
            .and_then(|p| crate::quick_save::SaveFiles::beside(p, &MenuLook::embedded().saves));
        // And so does the progress of the campaign (WP12.8-6).
        self.campaign.progress = crate::campaign_progress::ProgressStore::new(None);
        if let Some(p) = store.path() {
            self.campaign.progress = crate::campaign_progress::ProgressStore::beside(
                p,
                &MenuLook::embedded().campaign.file,
            );
        }
        self.store = store;
        self.refresh_last_match();
    }
}

/// The menus and the scene swap (WP11.5a, [`crate::menu`], `docs/rules/menus.md`).
impl Runner {
    /// The menu `--menu` asked for, once the sim has reached `--shots-tick`.
    fn open_pending_menu(&mut self, ctx: &mut Context) {
        if let Some(preset) = self.pending_menu
            && self.snap.tick().0 >= self.options.shots_tick
        {
            self.pending_menu = None;
            let out = self.menu.open_preset(preset);
            self.apply_outcomes(ctx, out);
        }
    }

    /// This frame's menu input: what the menu's buttons were clicked for, Esc, and the key a
    /// rebinding waits for. In a scene without menus (the crowd, the benchmark) there is none.
    fn handle_menu(&mut self, ctx: &mut Context) {
        let mut events: Vec<Event> = self
            .hud
            .take_menu_actions()
            .into_iter()
            .map(Event::Click)
            .collect();
        if self.menus {
            if self.menu.capturing().is_some() {
                // Every key goes to the menu, Esc (which ends the wait) included.
                events.extend(ctx.input().keys_pressed_now().into_iter().map(Event::Key));
            } else if ctx.actions().pressed(Action::Quit) {
                match EscKey::for_frame(self.menu.is_open(), self.mode_is_on()) {
                    EscKey::ToMenu => events.push(Event::Escape),
                    EscKey::EndMode => {
                        // A mode that is on ends first; the next Esc opens the menu (WP6.6).
                        self.end_mode();
                    }
                    EscKey::OpenPause => {
                        let out = self.menu.open_pause();
                        self.apply_outcomes(ctx, out);
                    }
                }
            }
        }
        for event in events {
            let out = self.menu.handle(event);
            self.apply_outcomes(ctx, out);
        }
    }

    /// The engine has (re)read `input.ron`: the menu takes it as the shipped keys (dropping the
    /// player's overrides that clash with it, and saying so) and the player's keys go back over it.
    fn reload_shipped_keys(&mut self, ctx: &mut Context) {
        for warning in self.menu.set_shipped(ctx.bindings().clone()) {
            eprintln!("sf_game: settings: {warning}");
        }
        ctx.set_bindings(self.menu.settings().effective_bindings(self.menu.shipped()));
    }

    /// Does what the menu asked for.
    fn apply_outcomes(&mut self, ctx: &mut Context, outcomes: Vec<Outcome>) {
        for outcome in self.apply_to_game(outcomes) {
            match outcome {
                Outcome::Quit => {
                    println!("quit requested");
                    ctx.request_exit();
                }
                Outcome::Changed(change) => self.apply_change(ctx, change),
                Outcome::PlayTest(which) => {
                    if let Some(audio) = &mut self.audio {
                        play_test_sound(audio, which);
                    }
                }
                _ => {}
            }
        }
    }

    /// The part of what the menu asked for that needs no window: holding and releasing the sim, and
    /// playing a scene from its start. Returns what is left for the window and the engine (leaving the
    /// program, changed settings).
    fn apply_to_game(&mut self, outcomes: Vec<Outcome>) -> Vec<Outcome> {
        let mut left = Vec::new();
        for outcome in outcomes {
            match outcome {
                Outcome::Paused | Outcome::MainMenu => {
                    if outcome == Outcome::MainMenu {
                        self.enter_backdrop();
                    }
                    // The start menu may be about to show "Watch last game": the file may be there now.
                    self.refresh_last_match();
                    // Not a command: the sim thread simply steps no tick until it is released.
                    self.sim.set_paused(true);
                    self.pointer.cancel();
                }
                Outcome::Resumed => self.sim.set_paused(false),
                Outcome::QuickSave => {
                    let _ = self.quick_save();
                }
                Outcome::ListSaves => self.refresh_saves(),
                Outcome::ListMaps => self.refresh_maps(),
                Outcome::StartSkirmish { map, level } => self.start_skirmish(map, level),
                Outcome::ListCampaign => self.refresh_campaign(),
                Outcome::StartMission { mission } => self.start_mission(mission),
                Outcome::LoadSave(index) => self.load_from_list(index),
                Outcome::DeleteSave(index) => self.delete_from_list(index),
                Outcome::WatchSave(index) => self.watch_from_list(index),
                Outcome::WatchLast => self.watch_last(),
                Outcome::Restart => self.begin(None, None),
                Outcome::StartMatch => self.begin(Some(Scene::Match), None),
                Outcome::StartAiMatch { level } => self.begin(Some(Scene::Match), Some(level)),
                Outcome::StartSandbox => self.begin(Some(Scene::Sandbox), None),
                Outcome::Quit | Outcome::Changed(_) | Outcome::PlayTest(_) => left.push(outcome),
            }
        }
        left
    }

    /// Plays `scene` from its start, or the same scene again (`None`): a new world from the same
    /// match file or sandbox setup, so the same seed and the same starting objects. The sim of the
    /// scene that was left is stopped and joined. `ai` (WP9.4c, the start menu's match against the computer)
    /// is the level of the computer opponent: the match is then `m1_ai` played at that level; with
    /// `None` and a scene, the match is the default one with no computer; a restart keeps both.
    fn begin(&mut self, scene: Option<Scene>, ai: Option<&'static str>) {
        self.begin_with(scene, ai, None);
    }

    /// [`Runner::begin`] with the match file to play: `file` (a name or a path as `--match` takes it: the setup screen's
    /// map, WP15.1b-2, or a mission of the campaign, WP12.8-6, which has no `ai`). With `None` it is `m1_ai` of
    /// `ai_levels.ron` for the match against the computer and the default match otherwise. Whether the scene plays;
    /// if not, the start menu is open and says so.
    fn begin_with(
        &mut self,
        scene: Option<Scene>,
        ai: Option<&'static str>,
        file: Option<PathBuf>,
    ) -> bool {
        // The match file asked for; `None` = the default one, which has no computer.
        let file = match (ai, file) {
            (Some(_), None) => Some(crate::ai_level::AiLevels::embedded().ai_match_path()),
            (_, file) => file,
        };
        // The scene under the start menu has not run a tick: playing it needs no new world. That is so
        // only for the scene as it is: a match against the computer is the one the options hold already,
        // at the level asked for, or it is built.
        let same_ai = match ai {
            // The plain match is the default match file: a pristine named file (`--match m1_ai`) is not it.
            None => {
                self.options.ai_level.is_none() && self.options.match_file.clone().flatten() == file
            }
            Some(level) => {
                self.options.match_file == Some(file.clone())
                    && self.options.ai_level.as_deref() == Some(level)
            }
        };
        // A replay is not a scene that a menu entry may start as it stands, nor is a match with the waves of a
        // measurement (`--waves`): it is built anew below.
        if self.pristine
            && scene == Some(self.options.scene)
            && same_ai
            && self.options.replay.is_none()
            && self.options.waves.is_none()
        {
            return self.play();
        }
        let mut options = self.options.clone();
        if let Some(scene) = scene {
            options.scene = scene;
            options.match_file = (scene == Scene::Match).then_some(file);
            options.ai_level = ai.map(str::to_owned);
            // A match or sandbox started from a menu is a game that is played, not the replay the session began with
            // (a restart, with no scene, stays what it is).
            options.replay = None;
            // The same for the waves of a measurement (WP11.20w-1).
            options.waves = None;
        }
        options.menu = false;
        options.open_menu = None;
        // A restart plays the match from its start, also after a load; `--save-at` was for the first game.
        options.load = None;
        options.save_at = None;
        let made = make_map(&options).and_then(|map| {
            // The pack goes into the new runner; if that fails it is gone (only `--models` gives
            // one, and only a scene that cannot be built fails).
            Runner::with_sim(
                options.clone(),
                map,
                self.lod,
                self.pack.take(),
                self.failed.clone(),
                self.sim_config.clone(),
            )
        });
        match made {
            Ok(fresh) => {
                // The game that ends here keeps its own record (`--record`).
                if self.options.record.is_some() {
                    self.record_restarts += 1;
                    let exit = self.sim.stop().clone();
                    self.write_record(&exit, Some(self.record_restarts));
                }
                // A restart of a replay the player started from a menu is still that replay.
                let from_menu = self.replay.as_ref().is_some_and(|r| r.from_menu);
                self.replace_scene(fresh, options);
                self.attach_scene();
                self.apply_look_settings();
                // Not a tick of it has run, also if it has to wait for the ground.
                self.pristine = true;
                if let Some(replay) = self.replay.as_mut() {
                    replay.from_menu = from_menu;
                }
                self.play()
            }
            Err(e) => {
                eprintln!("sf_game: cannot start: {e}");
                self.menu.open_start();
                // The reason names files of the player's computer: it is for the log.
                let words = &MenuLook::embedded().skirmish;
                self.menu.say(words.broken.as_str(), true);
                self.sim.set_paused(true);
                false
            }
        }
    }

    /// Takes everything that belongs to a scene from `fresh` (a runner built for it) and leaves the
    /// window, the renderer, the audio, the HUD, the settings and the menu as they are. Every field of
    /// the runner is named, so a field that WP adds later has to be put on one side or the other
    /// before this compiles.
    fn replace_scene(&mut self, fresh: Runner, options: Options) {
        // The writes still on their way belong to the game that ends: they are finished and told first, so no
        // file is left half written and no result is lost (WP13.3b-3).
        // A last match asked for and not answered yet is finished first: a Restart or a Watch in the frame the
        // result showed must not lose it (WP13.2c).
        self.settle_last_match();
        self.finish_writes();
        let Runner {
            // The scene.
            map,
            ground,
            cell_layer,
            cells_tick,
            ore_view,
            ghosts,
            props,
            dress,
            bed,
            bridges,
            anims,
            recoils,
            gear: _,
            fog_applied,
            behind_seen,
            instancer,
            fx,
            mission,
            pack,
            looks,
            buildings,
            cells,
            units,
            skirmish_units,
            sim,
            snap,
            hovered,
            selection,
            pointer,
            selection_view,
            hits,
            hover,
            cursor_kind,
            build,
            tool,
            aim,
            command,
            catalog,
            produce_pick,
            tab_follow,
            rejected_seen,
            refusal,
            queue_notice,
            camera,
            pending_save,
            save_identity,
            pending_files,
            replay,
            last_match_asked,
            mission_end,
            campaign: _,
            briefing: _,
            saves: _,
            autosave: _,
            notice: _,
            dropped_files: _,
            writer: _,
            landed: _,
            list_reads: _,
            zoom_bands: _,
            icons_on: _,
            // The shell.
            started: _,
            report_at: _,
            ticks: _,
            frames: _,
            exit_after: _,
            first_frame: _,
            renderer: _,
            icons: _,
            audio: _,
            ra_play_error: _,
            hud: _,
            ticks_shown: _,
            lod: _,
            fx_sound: _,
            unit_voices: _,
            announcer: _,
            alerts: _,
            music_load_logged: _,
            stats: _,
            terrain: _,
            draw_calls: _,
            frame_ms: _,
            build_ms: _,
            pick_ms: _,
            upload_ms: _,
            render_ms: _,
            tick_ms: _,
            fog_ms: _,
            last_frame: _,
            hitch: _,
            record_restarts: _,
            auto_zoom: _,
            unit_view: _,
            hover_at: _,
            debug: _,
            viewport: _,
            opening,
            options: _,
            bench: _,
            shots: _,
            sim_micros_seen: _,
            cursor_art: _,
            os_cursor_hidden: _,
            menu: _,
            stage: _,
            store: _,
            sim_config: _,
            pristine: _,
            start: _,
            menus: _,
            pending_menu: _,
            failed: _,
            terrain_photo: _,
            terrain_splat: _,
            terrain_tufts: _,
            terrain_water: _,
            grade: _,
            light: fresh_light,
            sun_shadows: _,
            msaa: _,
            decals: _,
            wear: fresh_wear,
            decal_note: _,
            decals_filled: _,
            fx_load: _,
            sprite_sheet,
            smoke: _,
            smoke_note: _,
            grade_pinned: _,
            gpu_passes: _,
            gpu_ms: _,
            gpu_shadow_ms: _,
            gpu_scene_ms: _,
            reload_looks: _,
            pending_looks: _,
            gizmos: _,
            gizmos_were_active: _,
        } = fresh;
        // A new match started in-process (restart, load, a menu) brings the light of its own mission
        // file, as `start_look` gave the fresh runner (sweep fix of WP11.11b); the file watch stays.
        if follow_light(
            &mut self.light,
            &mut self.grade,
            self.grade_pinned,
            &fresh_light,
        ) && let Some(renderer) = &mut self.renderer
        {
            renderer.set_lighting(self.light.lighting());
            renderer.set_haze_light(self.light.haze_colours());
            renderer.set_flash(self.light.flash());
            renderer.set_bloom_light(self.light.bloom_light());
            renderer.set_grade(*self.grade.params());
        }
        // The sun shadow follows the light's preset (WP11.11c).
        let sun = self.sun_shadow();
        if let Some(renderer) = &mut self.renderer
            && renderer.sun_shadow() != sun.as_ref()
        {
            renderer.set_sun_shadow(sun);
        }
        // The speed seen belongs to the replay that ends here.
        self.ticks_shown = 0;
        self.map = map;
        self.ground = ground;
        self.cell_layer = cell_layer;
        self.cells_tick = cells_tick;
        self.ore_view = ore_view;
        // A new game remembers no ghosts and has shown no fog yet (WP8.3).
        self.ghosts = ghosts;
        self.props = props;
        self.dress = dress;
        self.bed = bed;
        self.bridges = bridges;
        self.anims = anims;
        self.recoils = recoils;
        // A new game starts every wheel at phase 0 (WP11.11o).
        self.gear.reset();
        self.fog_applied = fog_applied;
        self.behind_seen = behind_seen;
        self.instancer = instancer;
        self.fx = fx;
        self.sprite_sheet = sprite_sheet;
        // A new game starts without the marks and tracks of the last one (WP11.11e).
        self.decals.clear();
        self.decals_filled = false;
        // Nor with its trodden ground (WP11.18c2): `self.map` is the new one here.
        self.wear.start(&self.map, &fresh_wear.dressing());
        self.mission = mission;
        self.pack = pack;
        self.looks = looks;
        self.buildings = buildings;
        self.cells = cells;
        self.units = units;
        self.skirmish_units = skirmish_units;
        // The old sim thread is stopped and joined as its handle is dropped.
        self.sim = sim;
        self.snap = snap;
        self.hovered = hovered;
        self.selection = selection;
        self.pointer = pointer;
        self.selection_view = selection_view;
        self.hits = hits;
        self.hover = hover;
        self.cursor_kind = cursor_kind;
        self.build = build;
        self.tool = tool;
        self.aim = aim;
        self.command = command;
        self.catalog = catalog;
        self.produce_pick = produce_pick;
        self.tab_follow = tab_follow;
        self.rejected_seen = rejected_seen;
        self.refusal = refusal;
        self.queue_notice = queue_notice;
        self.camera = camera;
        self.camera.set_viewport(self.viewport.0, self.viewport.1);
        self.opening = opening;
        // A save asked for in the game that ends is dropped with its thread: said, not silent.
        self.warn_pending_save("the game it was asked for ended");
        self.pending_save = pending_save;
        self.save_identity = save_identity;
        // The quick saves still waiting end with their thread: said (and cleared) before the fresh, empty list
        // takes their place.
        self.drop_pending_files();
        self.pending_files = pending_files;
        self.replay = replay;
        self.last_match_asked = last_match_asked;
        self.mission_end = mission_end;
        self.options = options;
        // Whatever comes in is not the backdrop; `enter_backdrop` says so after it.
        self.show_stage(false);
        // The sidebar is the HUD's, which stays; a new scene starts on its default tab at the top.
        self.hud.reset_sidebar();
        // A new game: nothing has been counted, played or heard yet.
        self.sim_micros_seen = 0;
        self.ticks = 0;
        self.fx_sound.reset();
        self.unit_voices.reset();
        self.reset_announcer();
        // The autosave counts from the new game's tick.
        self.reset_autosave();
    }

    /// Starts the announcer again for the scene the runner holds: a loaded game (`options.load`, WP13.1e-3) is
    /// settled, only its first snapshot is the baseline; any other starts with the settle window. The one place
    /// that decides it, for `replace_scene` and for the announcer `on_start` makes ([`Runner::new_announcer`]).
    fn reset_announcer(&mut self) {
        if self.options.load.is_some() {
            self.announcer.reset_loaded();
        } else {
            self.announcer.reset();
        }
        let _ = self.announcer.take_raised();
        self.alerts = crate::alerts::AlertBoard::default();
    }

    /// A new announcer with `config` (the audio system's, `on_start`), in the state the scene asks for.
    fn new_announcer(&mut self, config: sf_audio::AnnounceConfig) {
        self.announcer = Announcer::new(config);
        self.reset_announcer();
    }

    /// What the sim thread says about the play, for the hitch log (WP1.16a).
    fn sim_totals(&self, exit: &crate::sim_thread::SimExit, tick_ms: &Samples) -> SimTotals {
        let counters = self.sim.counters();
        SimTotals {
            ticks: exit.ticks,
            late_snapshots: counters.late_publishes,
            behind_passes: counters.behind_passes,
            clock_resets: counters.clock_resets,
            late_commands: counters.late_commands,
            tick_ms_max: tick_ms.0.iter().copied().fold(0.0, f64::max),
            slow_ticks: self.sim.all_slow_ticks(),
            thinks: counters.thinks,
            think_ms_mean: if counters.thinks == 0 {
                0.0
            } else {
                counters.think_micros as f64 / counters.thinks as f64 / 1e3
            },
            think_ms_max: counters.think_max_micros as f64 / 1e3,
        }
    }

    /// Writes the command record of the game that just ended (`--record`, WP1.16a); `restart` is
    /// `Some(n)` for the n-th game a restart ended, which gets a file of its own.
    fn write_record(&self, exit: &crate::sim_thread::SimExit, restart: Option<u32>) {
        let Some(path) = &self.options.record else {
            return;
        };
        if self.options.scene != Scene::Match {
            return;
        }
        let assets = sf_engine::AssetRoot::resolve().root().to_path_buf();
        let named = self.options.match_file.as_ref().and_then(Option::as_deref);
        let match_file = crate::matchplay::file_path(named, &assets);
        let path = restart.map_or_else(|| path.clone(), |n| crate::record::restart_path(path, n));
        match crate::record::write_at_level(
            &path,
            exit,
            self.cells,
            &assets,
            &match_file,
            self.options.ai_level.as_deref(),
        ) {
            Ok(n) => println!(
                "record: wrote {} ({n} commands, {} ticks)",
                path.display(),
                exit.ticks
            ),
            Err(e) => eprintln!("sf_game: record: {e}"),
        }
    }

    /// The landmarks the scene shows on the ground (a grid of pillars and a few blocks, development
    /// scenery). None in a session that opened on the start menu (`Options::landmarks`). A world with vision rules has none (WP8.3): they would stand out of the shroud. Nor has a match
    /// shown without its fog (`--reveal`).
    fn scene_markers(&self) -> Vec<sf_render::scene::SceneObject> {
        if !self.options.landmarks
            || self.snap.fog_version().is_some()
            || self.snap.watching().is_none()
        {
            return Vec::new();
        }
        let (ground, map) = (&self.ground, &self.map);
        world_markers(map.width().min(map.height()), |x, z| {
            ground.height(f64::from(x), f64::from(z)) as f32
        })
    }

    /// Starts making the ground of the map on a thread (WP11.11v), from the photo tiles, the splat, the tufts and the moving
    /// water the options ask for ([`terrain_sets`]), and beside it the mip chains of the scene's models. A set that fails to load is reported
    /// there and the generated look stays.
    fn ground_job(
        &self,
        renderer: &sf_render::renderer::Renderer,
    ) -> std::thread::JoinHandle<(sf_render::MadeGround, sf_render::ModelMips)> {
        let mut job = renderer.ground_job();
        let (map, options) = (self.map.clone(), self.options.clone());
        let bed = self.bed.clone();
        let ditches = self.wear.ditches().to_vec();
        let meshes = self.instancer.models().extra_meshes().to_vec();
        let mips = boot::job("sf_game mips", move || sf_render::ModelMips::of(&meshes));
        boot::job("sf_game ground", move || {
            let began = Instant::now();
            let root = sf_engine::AssetRoot::resolve().root().to_path_buf();
            fill_ground(&mut job.sources, &options, &root, bed);
            lap("the tiles of the ground read", began);
            // A drainage channel is grass to the ground's look (WP12.9-8); only the picture is told so.
            let drawn = job.sources.splat.is_some();
            let picture = crate::wear_feed::picture_map(&map, &ditches, drawn);
            let ground = job.make(&picture, &sf_render::TerrainConfig::embedded());
            (ground, boot::joined(mips))
        })
    }

    /// Decides which tiles the ground of this scene is made from, and reads them.
    fn decide_terrain_photo(&mut self) {
        let root = sf_engine::AssetRoot::resolve().root().to_path_buf();
        (
            self.terrain_photo,
            self.terrain_splat,
            self.terrain_tufts,
            self.terrain_water,
        ) = terrain_sets(&self.options, &root);
        self.terrain_water = as_it_lies(self.terrain_water.take(), self.bed.is_some());
        self.fit_ground();
    }

    /// The scene was made before the tiles of its ground were read. When they did not load, the ground is drawn without the moving water,
    /// so the water lies no lower either and no kit stands on the bridges.
    fn fit_ground(&mut self) {
        let low = self
            .terrain_water
            .as_ref()
            .is_some_and(|w| w.bed.drop_m > 0.0);
        if !low {
            self.raise_water();
        }
    }

    /// Takes the low water back, all of it: level ground, no bed and no kit. Says whether there was any. The renderer is given the ground after
    /// this, by the one who calls it.
    fn raise_water(&mut self) -> bool {
        if self.bed.take().is_none() {
            return false;
        }
        self.ground = Arc::new(TerrainGround::with_water(&self.map, None));
        self.camera.set_ground(self.ground.clone());
        let range = (self.ground.min_height(), self.ground.max_height());
        self.instancer
            .set_height_range(range.0 as f32, range.1 as f32);
        self.bridges = crate::bridge_view::BridgeBook::default();
        // The parts go now, not with the next tick: a held game has none.
        self.instancer.update_tick(
            scene_motions_with(&self.looks, &self.snap, &self.ghosts, Some(&self.props))
                .chain(self.dress.motions().iter().copied()),
        );
        true
    }

    /// Gives the renderer and the minimap the scene that was just swapped in (the same steps as
    /// `on_start` takes for the first one).
    fn attach_scene(&mut self) {
        // The steps of the start make its ground.
        if self.start.takes_new_scene() {
            return;
        }
        // Decided before the renderer is looked at, so a scene without one (the runner tests) still
        // records what it would hand over.
        self.decide_terrain_photo();
        let Some(mut renderer) = self.renderer.take() else {
            return;
        };
        renderer.set_terrain_photo(self.terrain_photo.clone());
        renderer.set_terrain_splat(self.terrain_splat.clone());
        renderer.set_terrain_tufts(self.terrain_tufts.clone());
        renderer.set_terrain_water(self.terrain_water.clone());
        renderer.set_terrain_bed(self.bed.clone());
        // A drainage channel is grass to the ground's look (WP12.9-8); only the picture is told so.
        let picture = crate::wear_feed::picture_map(
            &self.map,
            self.wear.ditches(),
            self.terrain_splat.is_some(),
        );
        renderer.set_terrain(&picture);
        self.wear.resend();
        renderer.set_terrain_lod(self.lod);
        self.hand_decal_atlas(&mut renderer);
        self.hand_smoke_flipbook(&mut renderer);
        self.hand_sprite_sheet(&mut renderer);
        if let Some(layer) = self.cell_layer.take() {
            renderer.set_cell_layer(layer);
        }
        renderer.set_scene(&self.scene_markers());
        if self.options.reserve {
            renderer.reserve_units(&self.instancer);
        }
        self.hud.rebake_minimap(&renderer, &self.map);
        self.renderer = Some(renderer);
        self.ore_view.forget();
        self.fog_applied.forget();
        self.sync_fog();
        self.show_ore();
    }

    /// The UI scale and the player colours of the settings, for a scene that was just made and at the start.
    fn apply_look_settings(&mut self) {
        let settings = self.menu.settings();
        let (scale, choice) = (settings.ui_scale, settings.palette);
        self.hud.set_user_scale(scale);
        self.hud.set_hud_edges(settings.hud_edges);
        self.apply_palette(choice, false);
    }

    /// Puts the player colours of `choice` on the units, the icons and the minimap. The standard set
    /// is what the style has: it is put back only when `restore` (the player came back from the
    /// other set), not at the start, so an edited `units.ron` keeps its colours.
    fn apply_palette(&mut self, choice: crate::settings::PaletteChoice, restore: bool) {
        let colours = match crate::palette::player_colours(choice) {
            Some(colours) => Some(colours),
            None if restore => Some(crate::palette::standard_colours()),
            None => None,
        };
        if let Some(colours) = colours
            && let Err(e) = self.instancer.set_palette(&colours)
        {
            eprintln!("sf_game: player colours: {e}");
        }
        self.hud
            .set_owner_dots(crate::palette::minimap_dots(choice));
    }

    /// A change that needs no window or engine: written to the settings file at once, `true` when
    /// `change` was one (the AI level, WP9.4c: it is only read when a match starts).
    fn apply_change_without_window(&mut self, change: Change) -> bool {
        if !matches!(change, Change::AiLevel | Change::SkirmishMap) {
            return false;
        }
        let settings = self.menu.settings().clone();
        self.store.save(&settings);
        true
    }

    /// A setting changed in the menu: apply it to the window, the engine or the picture, and write the
    /// settings.
    fn apply_change(&mut self, ctx: &mut Context, change: Change) {
        use crate::settings::WindowMode;
        if self.apply_change_without_window(change) {
            return;
        }
        let settings = self.menu.settings().clone();
        match change {
            Change::Window => ctx.set_fullscreen(settings.window == WindowMode::Borderless),
            Change::FrameCap => ctx.set_frame_cap(settings.frame_cap),
            Change::Vsync => {
                if let Some(renderer) = &mut self.renderer {
                    let present = if settings.vsync {
                        sf_render::Present::Vsync
                    } else {
                        sf_render::Present::Uncapped
                    };
                    let info = renderer.set_present(present);
                    println!(
                        "present: {}{}",
                        info.mode,
                        info.note
                            .as_ref()
                            .map_or(String::new(), |n| format!(", NOTE: {n}"))
                    );
                }
            }
            Change::UiScale => self.hud.set_user_scale(settings.ui_scale),
            Change::Palette => self.apply_palette(settings.palette, true),
            Change::HudEdges => self.hud.set_hud_edges(settings.hud_edges),
            // The next frame reads it.
            Change::ReduceMotion => {}
            Change::Keys => ctx.set_bindings(settings.effective_bindings(self.menu.shipped())),
            Change::Volume(which) => {
                let now = self.menu.sound_now();
                if let Some(audio) = &mut self.audio {
                    apply_mix(audio, &now.mix);
                    // Heard at once, so the player can set it by ear.
                    play_test_sound(audio, which);
                }
            }
            // Saved above, in `apply_change_without_window`.
            Change::AiLevel | Change::SkirmishMap => {}
            Change::RaAudio => {
                let now = self.menu.sound_now();
                if let Some(audio) = &mut self.audio {
                    audio.enable_original_audio(&now.ra);
                }
            }
        }
        self.store.save(&settings);
    }

    /// How far the reading of the player's Red Alert files is, for the sound page.
    fn ra_load(&self) -> crate::menu::RaLoad {
        use crate::menu::RaLoad;
        let Some(audio) = &self.audio else {
            return RaLoad::Off;
        };
        match audio.original_audio_status() {
            sf_audio::RaStatus::Off => RaLoad::Off,
            sf_audio::RaStatus::Loading => RaLoad::Loading,
            sf_audio::RaStatus::Ready { mapped } => RaLoad::Ready {
                mapped,
                found: audio
                    .original_audio_catalog()
                    .map_or(0, |c| c.sound_count()),
            },
        }
    }
}

/// Where the game cursor is drawn this frame, if anywhere. A `--shots` run
/// takes its pictures with whatever the X pointer happens to be doing, so it
/// draws the cursor only where `--hover x,y` puts it (`hover`); without that
/// the screenshots would depend on the pointer. Outside a `--shots` run it is
/// `frame_cursor`: the `--hover` position or the pointer (`None` over the UI,
/// a panel or outside the window).
fn game_cursor_at(
    shots: bool,
    hover: Option<(f32, f32)>,
    frame_cursor: Option<(f32, f32)>,
) -> Option<(f32, f32)> {
    if shots { hover } else { frame_cursor }
}

/// An order in words, for the F1 panel: `idle`, `move (x, y)`, `attack 12v0`.
fn order_text(order: sf_sim::Order, world: &SimSnapshot) -> String {
    use sf_sim::{GuardTarget, Order};
    let point = |p: sf_math::Vec2| {
        let [x, y] = sf_math::render_bridge::vec2_to_f32(p);
        format!("({x:.1}, {y:.1})")
    };
    let id_text = |id: sf_sim::EntityId| {
        if world.is_alive(id) {
            id.to_string()
        } else {
            format!("{id} (gone)")
        }
    };
    match order {
        Order::Idle => "idle".to_owned(),
        Order::Move(p) => format!("move {}", point(p)),
        Order::Attack(id) => format!("attack {}", id_text(id)),
        Order::AttackMove(p) => format!("attack-move {}", point(p)),
        Order::Guard(GuardTarget::Point(p)) => format!("guard {}", point(p)),
        Order::Guard(GuardTarget::Entity(id)) => format!("guard {}", id_text(id)),
        Order::Scatter => "scatter".to_owned(),
        Order::HoldPosition => "hold position".to_owned(),
        Order::Pursue(id) => format!("engage {}", id_text(id)),
        Order::AttackGround(p) => format!("force fire at {}", point(p)),
        Order::AttackProp { index, .. } => format!("force fire at prop {index}"),
    }
}

/// A sim entity as the instancer wants it. The positions are in cells;
/// `Motion::from_fixed` is where they become metres (B12). A structure under construction gets
/// the shape of its stage, from the snapshot's construction (WP6.3); the game and the tests call
/// this one function.
pub fn motion_of(looks: &Looks, snap: &SimSnapshot, v: &EntityView) -> Motion {
    // A structure under construction is drawn as the stage its progress is in (WP6.3).
    let building = snap.construction_of(v.id).map(|c| c.permille());
    // A damaged or heavily damaged structure is drawn with that stage's model where the art has one (WP6.8).
    let stage = looks.damage_stage(snap, v);
    let motion = Motion::from_fixed(
        looks.shape_in_state(v, building, stage),
        v.owner.0,
        v.prev_pos,
        v.pos,
        v.prev_facing,
        v.facing,
    )
    .with_id(UnitId::from_parts(v.id.index(), v.id.generation()))
    .with_shadow_class(looks.shadow_class(v))
    // The barrel's fixed elevation by its weapon (WP11.8b).
    .with_barrel_pitch(looks.barrel_pitch(v));
    // A turret the simulation turns (WP4.5) drives the model's turret part.
    match v.turret {
        Some(t) => motion.with_turret(t.prev_facing, t.facing),
        None => motion,
    }
}

/// The motion of the view at `index` of `snap`, as [`motions_of`] draws it: [`motion_of`], marked as
/// a structure when it has a footprint, so it is drawn at the structure scale (zoom fix round 3).
pub fn view_motion(looks: &Looks, snap: &SimSnapshot, index: usize) -> Motion {
    motion_of(looks, snap, &snap.views()[index]).with_structure(snap.is_structure_at(index))
}

/// Everything the instancer draws for a snapshot: the entities, then the wrecks and the rubble (WP5.5) and the
/// structures coming down (WP11.14l-3),
/// which are numbered from the first slot no entity has. In a world with vision rules (WP8.3, WP8.4) an
/// entity the local player does not see is left out, and so is a wreck on a cell it does not see: the
/// instancer then neither draws, iconises nor picks it. In a world without them nothing is left out.
pub fn motions_of<'a>(
    looks: &'a Looks,
    snap: &'a SimSnapshot,
) -> impl Iterator<Item = Motion> + 'a {
    let first = crate::looks::first_wreck_slot(snap);
    snap.views()
        .iter()
        .enumerate()
        .filter(move |&(i, _)| snap.view_shown(i))
        .map(move |(i, _)| view_motion(looks, snap, i))
        .chain(
            snap.wrecks()
                .iter()
                .enumerate()
                .filter(move |&(_, w)| snap.wreck_shown(w))
                .filter_map(move |(n, w)| looks.wreck_motion(w, first + n as u32)),
        )
        .chain(shells_of(looks, snap))
}

/// The structures the player sees coming down (WP11.14l-3), numbered after the wrecks.
fn shells_of<'a>(looks: &'a Looks, snap: &'a SimSnapshot) -> impl Iterator<Item = Motion> + 'a {
    let mut next = crate::looks::first_wreck_slot(snap) + snap.wrecks().len() as u32;
    let seen = snap.wrecks().iter().filter(|w| snap.wreck_shown(w));
    seen.filter_map(move |w| {
        let shell = looks.shell_motion(w, next)?;
        next += 1;
        Some(shell)
    })
}

/// [`motions_of`] and then the ghosts of structures last seen (WP8.3), numbered after the wrecks and
/// the structures coming down.
pub fn scene_motions<'a>(
    looks: &'a Looks,
    snap: &'a SimSnapshot,
    ghosts: &'a crate::fog_view::GhostBook,
) -> impl Iterator<Item = Motion> + 'a {
    scene_motions_with(looks, snap, ghosts, None)
}

/// [`scene_motions`] and then the map props the local player has seen (WP11.14i), each under its own slot
/// ([`crate::looks::PROP_SLOT_BASE`] and up), which no entity, wreck or ghost has. `None`: a scene without props.
pub fn scene_motions_with<'a>(
    looks: &'a Looks,
    snap: &'a SimSnapshot,
    ghosts: &'a crate::fog_view::GhostBook,
    props: Option<&'a crate::prop_view::PropBook>,
) -> impl Iterator<Item = Motion> + 'a {
    scene_motions_plain(looks, snap, ghosts)
        .chain(props.into_iter().flat_map(|p| p.motions().iter().copied()))
}

fn scene_motions_plain<'a>(
    looks: &'a Looks,
    snap: &'a SimSnapshot,
    ghosts: &'a crate::fog_view::GhostBook,
) -> impl Iterator<Item = Motion> + 'a {
    let first = crate::looks::first_wreck_slot(snap)
        + snap.wrecks().len() as u32
        + shells_of(looks, snap).count() as u32;
    motions_of(looks, snap).chain(ghosts.motions(snap, first))
}

/// Moves what the sim thread filed about the map props into `book`: the whole table when there is a new one, then
/// the events (WP11.14i).
pub fn take_props(sim: &SimHandle, book: &mut crate::prop_view::PropBook) {
    let update = sim.drain_props();
    if let Some(table) = &update.table {
        book.install(table);
    }
    book.apply(&update.events);
}

impl Runner {
    /// Translate this frame's actions into device-independent camera input.
    fn camera_input(&mut self, ctx: &Context, dt: f64) -> CameraInput {
        let actions = ctx.actions();
        let axis = |plus: Action, minus: Action| {
            f64::from(i8::from(actions.held(plus)) - i8::from(actions.held(minus)))
        };
        let cursor = ctx.input().cursor().map(|(x, y)| DVec2::new(x, y));
        let wheel = f64::from(ctx.input().wheel_delta());
        // The UI saw the mouse first: a wheel over it is not a zoom (the
        // `CameraZoom*` actions fire on the raw wheel, so skip them too).
        let wheel_blocked = self.hud.wheel_consumed() && wheel != 0.0;
        let (zoom_notches, cursor) = if wheel_blocked {
            (0.0, cursor)
        } else if self.auto_zoom {
            let size = ctx.size();
            let t = self.started.map_or(0.0, |s| s.elapsed().as_secs_f64());
            let notches = auto_zoom_notches(t, (t - dt).max(0.0));
            let at = DVec2::new(f64::from(size.width) * 0.7, f64::from(size.height) * 0.35);
            (notches, Some(at))
        } else if actions.pressed(Action::CameraZoomIn) || actions.pressed(Action::CameraZoomOut) {
            // A bound wheel gives fractional notches, a bound key one notch.
            let keys = f64::from(i8::from(actions.pressed(Action::CameraZoomIn)))
                - f64::from(i8::from(actions.pressed(Action::CameraZoomOut)));
            (if wheel != 0.0 { wheel } else { keys }, cursor)
        } else {
            (0.0, cursor)
        };
        // A slider being dragged owns the pointer: its position (even at the
        // screen edge) must not pan the camera.
        let ui_busy = self.debug.using_pointer();
        CameraInput {
            pan: if ui_busy {
                DVec2::ZERO
            } else {
                DVec2::new(
                    axis(Action::CameraPanRight, Action::CameraPanLeft),
                    axis(Action::CameraPanUp, Action::CameraPanDown),
                )
            },
            zoom_notches,
            cursor,
            drag: actions.held(Action::CameraDrag) && !ui_busy && !self.hud.middle_captured(),
        }
    }

    /// Milliseconds since the app started: the clock of double-clicks and
    /// double taps.
    fn now_ms(&self) -> u64 {
        self.started.map_or(0, |s| {
            s.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
        })
    }

    /// The entities whose picture touches `rect` in the frame just drawn.
    fn entities_in(&mut self, rect: ScreenRect) -> Vec<sf_sim::EntityId> {
        let (width, height) = self.viewport;
        let query = RectQuery {
            rect,
            view_proj: self.camera.view_proj(),
            viewport: [width as f32, height as f32],
        };
        self.instancer.pick_rect(&query, &mut self.hits);
        self.hits
            .iter()
            .map(|&id| selection_view::entity_of(id))
            .collect()
    }

    /// The select button and the group keys (WP3.3, [`crate::selection`]).
    /// A click picks the unit under the cursor (`hovered`, the picture's own
    /// answer for models and icons), a drag takes what the rectangle touches,
    /// a double-click what is of the same kind on the screen; shift adds or
    /// toggles; the number keys recall control groups and control + number
    /// assigns them. Which key or button each is lives in
    /// `assets/config/input.ron` (`SelectClick`, `SelectAdd`, `GroupAssign`,
    /// `Group1` to `Group9`). Selecting changes nothing in the world.
    fn handle_selection(&mut self, ctx: &Context) {
        let actions = ctx.actions();
        let ui_busy = self.hud.pointer_over_ui() || self.debug.pointer_over_panel();
        let cursor = ctx.input().cursor().map(|(x, y)| [x as f32, y as f32]);
        let now = self.now_ms();
        let scale = self.hud.scale();
        // The unit voice (WP11.2): the own units that can speak before this frame's step, and whether
        // the player did anything that sets the selection (a click, the release of a drag, a double
        // click, a group key). A drag in progress, or a selection that just stays, says nothing.
        // (Only the ids are copied here; which of them can speak is worked out below, and only when the
        // player acted, so a frame without a selection action costs one small copy.)
        let before_ids = self.selection.ids().to_vec();
        let mut acted = false;
        let mut additive_step = false;
        if actions.pressed(Action::SelectClick)
            && select_press_starts_selection(ui_busy, self.build.is_active(), self.mode_is_on())
            && let Some(at) = cursor
        {
            self.pointer.press(at);
        }
        if let Some(at) = cursor {
            self.pointer.moved(at, scale);
        }
        // A press and release inside one frame (a quick click on a slow
        // machine) shows as a pulse and never as held, so a button that is
        // not held while a press is being tracked counts as released.
        if actions.released(Action::SelectClick)
            || (self.pointer.is_down() && !actions.held(Action::SelectClick))
        {
            let additive = actions.held(Action::SelectAdd);
            additive_step = additive;
            let gesture = match cursor {
                Some(at) => self.pointer.release(at, now, scale),
                None => {
                    self.pointer.cancel();
                    None
                }
            };
            let hit = self
                .hovered
                .as_ref()
                .map(|p| selection_view::entity_of(p.id));
            acted = gesture.is_some();
            match gesture {
                Some(Gesture::Click { double: false }) => {
                    self.selection.click(&self.snap, hit, additive);
                }
                Some(Gesture::Click { double: true }) => {
                    let (width, height) = self.viewport;
                    let screen = ScreenRect::viewport([width as f32, height as f32]);
                    let in_view = self.entities_in(screen);
                    self.selection
                        .select_same_kind(&self.snap, hit, &in_view, additive);
                }
                Some(Gesture::Drag(rect)) => {
                    let found = self.entities_in(rect);
                    self.selection.drag(&self.snap, &found, additive);
                }
                None => {}
            }
        }
        // A click on the cell of a group does what its number key does.
        let clicked = self.hud.take_group_click();
        let assign = actions.held(Action::GroupAssign);
        for (n, action) in Action::GROUPS.into_iter().enumerate() {
            if !actions.pressed(action) && clicked != Some(n) {
                continue;
            }
            if assign {
                self.selection.assign_group(n);
                println!("group {}: {} units", n + 1, self.selection.group(n).len());
            } else {
                let recall = self.selection.recall_group(&self.snap, n, now);
                acted |= recall != Recall::Empty;
                additive_step = false;
                if let Recall::Centre([x, y]) = recall {
                    // In the middle of the part of the window the deck leaves free (WP11.17i).
                    let at = DVec2::new(
                        f64::from(x * METRES_PER_CELL),
                        f64::from(y * METRES_PER_CELL),
                    );
                    self.centre_camera(ctx.scale_factor(), at);
                }
            }
        }
        if acted {
            let can_speak = |id: &sf_sim::EntityId| {
                crate::selection::facts(&self.snap, *id)
                    .is_some_and(|f| f.class == sf_sim::UnitClass::Mobile)
            };
            let before: Vec<_> = before_ids.iter().copied().filter(can_speak).collect();
            let after = self.selection.orderable(&self.snap);
            if let Some(voice) = selection_frame(acted, additive_step, &before, &after) {
                self.say(voice, &after);
            }
        }
    }

    /// A unit voice (WP11.2): `unit.select`, `unit.move` or `unit.attack` of the own units, through the
    /// brake of [`UnitVoices`], in the voice of the side of `units` ([`speaker_faction`], WP11.2d: Meridian
    /// joe, Veyran cori). Silent without a sound for the event, without audio or without a unit of a side.
    fn say(&mut self, voice: UnitVoice, units: &[sf_sim::EntityId]) {
        let now = self.now_ms();
        let Some(faction) = speaker_faction(&self.snap, units) else {
            return;
        };
        if let Some(audio) = &mut self.audio {
            self.unit_voices.speak(voice, faction, now, audio);
        }
    }

    /// What the mouse is over this frame, the cursor that goes with it and
    /// its drawing (WP3.5, [`crate::cursor`]). `at` is the mouse in pixels
    /// (`None` over the UI, an F1 panel or outside the window): the operating
    /// system's cursor stays visible there and the software cursor is not
    /// drawn. The hover is also what a right-click orders from
    /// ([`Runner::handle_orders`]), so the picture and the click share one
    /// decision.
    fn update_cursor(&mut self, ctx: &Context, at: Option<(f32, f32)>) {
        if self.bench.is_some() {
            return;
        }
        self.hover = Hover {
            entity: self
                .hovered
                .as_ref()
                .map(|p| selection_view::entity_of(p.id)),
            point: at
                .and_then(|(x, y)| {
                    self.camera
                        .ground_point(DVec2::new(f64::from(x), f64::from(y)))
                })
                .map(|g| vec2_metres_to_cells([g.x as f32, g.y as f32])),
            prop: None,
            edges: ctx.actions().edges(),
        };
        // The prop under the mouse is looked up only for force fire (WP11.14k), its key held or its button
        // aimed: a scan of the props.
        let held = Modifiers::from_actions(ctx.actions());
        let aim = self.aim.as_ref().map(|a| a.what);
        let modifiers = aim.map_or(held, |a| a.modifiers(held));
        self.hover.look_up_prop(&self.snap, &self.props, modifiers);
        self.cursor_kind =
            cursor::cursor_context(&self.snap, &self.selection, &self.hover, modifiers);
        if let Some(aim) = aim {
            self.cursor_kind = aim.cursor(&self.snap, &self.selection, &self.hover, held);
        }
        // A mode of the sidebar shows what a click will do (WP6.6): the spanner or the coin over a
        // structure it can act on, the forbidden sign elsewhere; the scroll arrows of the screen
        // edge still win, as in every row of `cursor.md`.
        if let Some(mode) = self.tool
            && cursor::scroll_cursor(self.hover.edges).is_none()
        {
            self.cursor_kind = crate::repair_mode::cursor(
                &self.snap,
                mode,
                self.hover.entity,
                commands::LOCAL_PLAYER,
            );
        }
        let drawn = match (&self.cursor_art, at) {
            (Some(art), Some(pos)) => {
                self.hud
                    .draw_cursor(art.set(), art.sprite_of(self.cursor_kind), pos);
                true
            }
            _ => false,
        };
        // The system cursor is hidden only while ours is drawn over the game
        // view; over a panel, the minimap or outside the window it is back.
        if drawn != self.os_cursor_hidden {
            ctx.window().set_cursor_visible(!drawn);
            self.os_cursor_hidden = drawn;
        }
    }

    /// The keys and clicks that give orders (WP3.4, [`crate::commands`]):
    /// move, queue, stop, scatter and hold position, to the selected units
    /// that can take them. Which key or button each is lives in
    /// `assets/config/input.ron` (`OrderMove`, `OrderQueue`, `OrderStop`,
    /// `OrderScatter`, `OrderHold`). They only schedule commands for the next
    /// tick; the simulation does the rest.
    fn handle_orders(&mut self, keys: &Keys, right_click: RightClick) {
        let actions = keys.actions();
        // A command button does what its key does.
        let clicked = self.command.take();
        let asked = |action: Action| {
            actions.pressed(action) || clicked.and_then(CommandButton::action) == Some(action)
        };
        let queued = actions.held(Action::OrderQueue);
        let ui_busy = self.hud.pointer_over_ui() || self.debug.pointer_over_panel();
        // A right-click gives the order the cursor shows (WP3.5): the same
        // `cursor_context` decides both. Over the UI there is no hover, so
        // nothing is ordered.
        if actions.pressed(Action::OrderMove) && !ui_busy && right_click == RightClick::Order {
            let modifiers = Modifiers::from_actions(actions);
            self.order_click(modifiers);
        }
        if asked(Action::OrderStop) {
            let ids = self.selection.orderable(&self.snap);
            if let Some(command) = commands::stop_command(&ids) {
                commands::issue(&self.sim, command);
            }
        }
        if asked(Action::OrderScatter) {
            let ids = self.selection.orderable(&self.snap);
            if let Some(command) = commands::scatter_command(&ids, queued) {
                commands::issue(&self.sim, command);
            }
        }
        if asked(Action::OrderHold) {
            let ids = self.selection.orderable(&self.snap);
            if let Some(command) = commands::hold_command(&ids, queued) {
                commands::issue(&self.sim, command);
            }
        }
    }

    /// The sidebar follows the selection (WP6.9): when the selection has changed and holds an own
    /// factory, the sidebar shows the tab of that factory ([`crate::sidebar::TabFollow`]). Only on a
    /// change, never every frame, so a tab the player picks by hand stays until the selection changes.
    fn follow_selection_tab(&mut self) {
        if let Some(tab) = self.tab_follow.update(&self.snap, &self.selection) {
            self.hud.show_sidebar_tab(tab);
        }
    }

    /// The cell under the mouse at `at` (pixels), if it points at the ground of the map.
    fn cell_under(&self, at: Option<(f32, f32)>) -> Option<sf_sim::Cell> {
        let (x, y) = at?;
        let ground = self
            .camera
            .ground_point(DVec2::new(f64::from(x), f64::from(y)))?;
        let cells = vec2_metres_to_cells([ground.x as f32, ground.y as f32]);
        let (cx, cy) = cells.cell();
        let (cx, cy) = (u32::try_from(cx).ok()?, u32::try_from(cy).ok()?);
        (cx < self.cells.0 && cy < self.cells.1).then(|| sf_sim::Cell::new(cx, cy))
    }

    /// The order of a click on the field with `modifiers`: the right click's, and that of a command button's aim
    /// (WP11.17m-5). The units get the order of the cursor; the selected factories (WP6.9) set or clear their rally
    /// point from the same cursor kind. Only the unit order has a voice: a rally click on its own says nothing, a
    /// mixed selection speaks as for a plain order. Whether the units got one.
    fn order_click(&mut self, modifiers: Modifiers) -> bool {
        let order = commands::right_click(&self.snap, &self.selection, &self.hover, modifiers);
        let rally = commands::rally_clicks(&self.snap, &self.selection, &self.hover, modifiers);
        let given = order.is_some();
        if let Some(command) = order {
            self.give_order(command);
        }
        for command in rally {
            commands::issue(&self.sim, command);
        }
        given
    }

    /// Sends an order of a click on the field, with the units' answer.
    fn give_order(&mut self, command: sf_sim::Command) {
        let voice = order_voice(&command);
        let units = order_units(&command).to_vec();
        commands::issue(&self.sim, command);
        if let Some(voice) = voice {
            self.say(voice, &units);
        }
    }

    /// Esc with a mode on: the mode ends and nothing is ordered (`handle_menu`).
    fn end_mode(&mut self) {
        self.tool = None;
        self.aim = None;
        println!("sidebar: mode off");
    }

    /// Whether a mode has the clicks on the field: Repair, Sell, or the aim of a command button.
    fn mode_is_on(&self) -> bool {
        self.tool.is_some() || self.aim.is_some()
    }

    /// The command buttons of this frame; `None` in a replay, where nobody gives orders.
    fn command_bar(&self, bindings: &sf_engine::Bindings) -> Option<command_bar::CommandBar> {
        if self.replay.is_some() {
            return None;
        }
        let kinds = crate::production_view::selected_factory(&self.snap, &self.selection)
            .map_or(0, |(_, function)| self.production_menu(function).len());
        let aiming = self.aim.as_ref().map(|a| a.what);
        command_bar::build(&self.snap, &self.selection, kinds, aiming, bindings)
    }

    /// A click on a command button: one that needs a target takes the next click on the field for it (a
    /// second click on it lets go), the others go to the handler of their key.
    fn handle_command_click(&mut self) {
        self.command = None;
        let Some(button) = self.hud.take_command_click() else {
            return;
        };
        let Some(what) = button.aim() else {
            self.command = Some(button);
            return;
        };
        if self.aim.as_ref().is_some_and(|a| a.what == what) {
            self.aim = None;
            return;
        }
        // One mode at a time.
        self.tool = None;
        self.build.cancel();
        self.aim = Some(Aiming::new(what, &self.selection));
    }

    /// The click on the field a command button waits for (WP11.17m-5), after the selection's handler, so the
    /// click that ends the aim selects nothing. The order button leaves; a click that is not the order does
    /// nothing and the aim stays; the order ends it, or with the queue key held the release of that key.
    /// Another selection ends it too, and the loss of the last unit that could take the order.
    fn handle_aim(&mut self, keys: &Keys) {
        let Some(aiming) = &self.aim else { return };
        let what = aiming.what;
        let queue = keys.actions().held(Action::OrderQueue);
        if aiming.let_go(queue) || !aiming.holds(&self.snap, &self.selection) {
            self.aim = None;
            return;
        }
        if self.hud.pointer_over_ui() || self.debug.pointer_over_panel() {
            return;
        }
        let actions = keys.actions();
        if actions.pressed(Action::OrderMove) {
            self.aim = None;
        } else if actions.pressed(Action::SelectClick) {
            let given = match what {
                Aim::Rally => self.set_rally(keys),
                _ => {
                    let held = Modifiers::from_actions(actions);
                    let click = what.click(&self.snap, &self.selection, &self.hover, held);
                    click.is_some_and(|modifiers| self.order_click(modifiers))
                }
            };
            if given && !self.aim.as_mut().is_some_and(|a| a.after_order(queue)) {
                self.aim = None;
            }
        }
    }

    /// The Repair and Sell modes (WP6.6, [`crate::repair_mode`]): with a mode on, the select button
    /// sends the command for the structure under the cursor (the simulation checks it again at its
    /// tick) and the order button leaves the mode. The mode stays on after a click, so several
    /// structures can be done one after the other; Esc leaves it too (`handle_menu`).
    fn handle_tool(&mut self, keys: &Keys) {
        let Some(mode) = self.tool else { return };
        if self.hud.pointer_over_ui() || self.debug.pointer_over_panel() {
            return;
        }
        let actions = keys.actions();
        if actions.pressed(Action::OrderMove) {
            self.tool = None;
            println!("sidebar: mode off");
        } else if actions.pressed(Action::SelectClick)
            && let Some(command) = crate::repair_mode::click(
                &self.snap,
                mode,
                self.hover.entity,
                commands::LOCAL_PLAYER,
            )
        {
            println!("sidebar: {command:?}");
            commands::issue(&self.sim, command);
        }
    }

    /// Building (WP6.2, [`crate::build_mode`]): B chooses the next structure, the select
    /// button places the chosen one on the ghost's cell, the order button puts it away; and
    /// the sim thread is told which place the ghost is on, so that its answer comes back in the
    /// snapshot. The refusals of the simulation are said on the console and in the notice strip.
    fn handle_build(&mut self, keys: &Keys, now: Instant) {
        let actions = keys.actions();
        let ui_busy = self.hud.pointer_over_ui() || self.debug.pointer_over_panel();
        let cursor = self
            .hover_at
            .or_else(|| keys.input().cursor().map(|(x, y)| (x as f32, y as f32)))
            .filter(|_| self.hover_at.is_some() || !ui_busy);
        let cell = self.cell_under(cursor);
        if actions.pressed(Action::BuildCycle) {
            self.build.cycle();
            match self.build.chosen() {
                Some(c) => println!(
                    "build: {} (left click places it, right click puts it away)",
                    c.id
                ),
                None => println!("build: nothing chosen"),
            }
        }
        if self.build.is_active() && !ui_busy {
            if actions.pressed(Action::OrderMove) {
                self.build.cancel();
                println!("build: nothing chosen");
            } else if actions.pressed(Action::SelectClick)
                && let Some(command) = self.build.click(cell)
            {
                commands::issue(&self.sim, command);
            }
        }
        let under = if self.build.is_active() { cell } else { None };
        let query = self.build.query(commands::LOCAL_PLAYER, under);
        self.build.ask(&self.sim, query);

        // What the simulation refused: said once each.
        let (total, last) = self.sim.rejected_builds();
        if total > self.rejected_seen {
            let new = usize::try_from(total - self.rejected_seen)
                .unwrap_or(usize::MAX)
                .min(last.len());
            if self.options.scene == Scene::Match
                && let Some(a) =
                    announce::refusal(&last[last.len() - new..], commands::LOCAL_PLAYER)
            {
                let at = self.now_ms();
                self.announcer.raise_live(a, at);
            }
            // Only the local player's own refusals go to its notice strip.
            for r in last[last.len() - new..]
                .iter()
                .filter(|r| r.player == commands::LOCAL_PLAYER)
            {
                let words = placement_view::click_refusal_words(
                    r.reason,
                    r.cell,
                    self.build.size_of(r.kind),
                    &|c| self.snap.is_visible(c),
                    &|k| self.build.name_of(k),
                );
                println!(
                    "build refused in tick {}: {} on ({}, {}): {words}",
                    r.tick.0,
                    self.build.name_of(r.kind),
                    r.cell.x,
                    r.cell.y
                );
                self.refusal = Some((words, now));
            }
            self.rejected_seen = total;
        }

        // Refused queue commands (WP11.2e): the line and the signal.
        let (total, last) = self.sim.rejected_production();
        let now_ms = self.now_ms();
        let announcer = (self.options.scene == Scene::Match).then_some(&mut self.announcer);
        self.queue_notice
            .take(total, &last, commands::LOCAL_PLAYER, now_ms, announcer);
    }

    /// Whether this scene draws the build deck: [`Runner::sidebar_model`] gives one.
    fn has_deck(&self) -> bool {
        self.replay.is_none() && self.catalog.is_some()
    }

    /// Puts `target` (metres) in the middle of the part of the window the player plays in
    /// ([`Hud::centre_camera`]), for the window as it is now.
    fn centre_camera(&mut self, scale_factor: f64, target: DVec2) {
        let deck = self.has_deck();
        self.hud
            .centre_camera(&mut self.camera, target, self.viewport, scale_factor, deck);
    }

    /// What this frame's HUD shows, and the camera moves that come before it. The dead leave the selection
    /// first, so no block of the frame shows them. Then the opening, then the mission's notes (WP10.3a):
    /// a mission that says where to look in the frame the match opens has the last word.
    fn frame_stats(&mut self, now: Instant, scale_factor: f64) -> HudStats {
        if !self.start.ready() {
            // The opening and the mission's look need the HUD's blocks, which come with the scene.
            return HudStats::default();
        }
        self.selection.forget_the_dead(&self.snap);
        self.apply_opening(scale_factor);
        let now_ms = self.now_ms();
        let (mission_camera, mission_lines) = self.mission.frame(
            &self.sim,
            commands::LOCAL_PLAYER,
            now_ms,
            self.hud.mission_cut(),
        );
        if let Some((x, z)) = mission_camera {
            self.centre_camera(scale_factor, DVec2::new(x, z));
        }
        if self.hud.is_hidden() {
            // `--no-hud` draws none of it.
            return HudStats::default();
        }
        // The panel first: the text readout has its words from it, so they are made once per frame.
        let panel = self.selection_panel();
        HudStats {
            selected: self.selection.len() as u32,
            inspecting: self.selection.inspected().is_some(),
            build_line: self.build_line(now),
            notice_line: {
                let words = &crate::production_view::shipped_look().refused;
                let now_ms = self.now_ms();
                self.queue_notice
                    .line(now_ms, words)
                    .or_else(|| self.notice_line(now))
            },
            money: self.money_hud(),
            production: self.production_lines(panel.as_ref()),
            panel,
            result: self.banner_result(),
            sidebar: self.sidebar_model(),
            replay: self.replay_hud(),
            mission_lines,
            clock: self
                .has_deck()
                .then(|| crate::match_view::clock(self.snap.tick().0)),
            units: self
                .has_deck()
                .then(|| crate::hud_mounts::unit_count(&self.snap, commands::LOCAL_PLAYER)),
            alert: self
                .alerts
                .line(now_ms, &crate::hud_layout::shipped_look().words.alerts),
            objectives: self.mission.objectives(&self.snap, commands::LOCAL_PLAYER),
            motion_ms: (!self.menu.settings().reduce_motion).then_some(now_ms),
            groups: self
                .replay
                .is_none()
                .then(|| crate::hud_mounts::group_cells(&self.selection, &self.snap)),
            // They need the player's keys, which the caller has.
            commands: None,
        }
    }

    /// Puts the base a match opens on in the middle of the play rectangle, once (the first frame; the
    /// window's size is known then): until then the camera stands on it exactly, as if the whole window
    /// were the field.
    fn apply_opening(&mut self, scale_factor: f64) {
        if let Some(base) = self.opening.take() {
            self.centre_camera(scale_factor, base);
        }
    }

    /// The sidebar of this frame (WP11.1, [`crate::sidebar`]): what the shown tab offers the local
    /// player, read from the snapshot. `None` in the scenes without one.
    fn sidebar_model(&self) -> Option<crate::sidebar::SidebarModel> {
        // A replay has no sidebar: nobody builds in it (WP13.2b).
        if !self.has_deck() {
            return None;
        }
        let catalog = self.catalog.as_ref()?;
        let player = commands::LOCAL_PLAYER;
        let sit =
            crate::sidebar::Situation::read(&self.snap, player, catalog, self.selection.ids());
        let model = crate::sidebar::model(
            catalog,
            &sit,
            self.hud.sidebar_tab(),
            self.build.chosen().map(|c| c.kind),
            crate::sidebar::power_reading(&self.snap, player),
            crate::sidebar_view::shipped_look(),
        );
        // The Repair and Sell buttons are live only in a world with repair and sale rules (WP6.6).
        Some(if self.snap.has_repair() {
            model.with_tools(self.tool)
        } else {
            model
        })
    }

    /// The handlers that give orders, build and produce, before the selection's (WP13.2b): the sidebar, the repair and
    /// sell modes, building and production. Nothing in a replay: nobody plays it, so a click, a key or the sidebar
    /// never reaches the world (the sim thread drops a command as well, but it is not sent in the first place).
    fn handle_play_before_selection(&mut self, keys: &Keys, now: Instant) {
        if self.replay.is_some() {
            return;
        }
        self.handle_command_click();
        self.handle_sidebar();
        self.handle_tool(keys);
        self.handle_build(keys, now);
        if self.tool.is_some() || self.build.is_active() {
            self.aim = None;
        }
        self.handle_production(keys);
    }

    /// The handlers after the selection's: orders, and the sidebar tab that follows the selection. Nothing in a
    /// replay (see [`Runner::handle_play_before_selection`]).
    fn handle_play_after_selection(&mut self, keys: &Keys, right_click: RightClick) {
        if self.replay.is_some() {
            return;
        }
        self.handle_orders(keys, right_click);
        self.handle_aim(keys);
        self.follow_selection_tab();
    }

    /// What the clicks on the sidebar asked for (WP11.1): choosing a structure starts the build mode
    /// of WP6.2 (its own left click then sends `BuildStructure`), the other buttons put it away,
    /// queue a unit or take one out. They send the commands of WP6.5; the simulation checks each
    /// again at its tick.
    fn handle_sidebar(&mut self) {
        use crate::sidebar::Action;
        for action in self.hud.take_sidebar_actions() {
            match action {
                Action::ToggleMode(mode) => {
                    // One mode at a time, and not together with a structure chosen to build.
                    self.tool = if self.tool == Some(mode) {
                        None
                    } else {
                        Some(mode)
                    };
                    if self.tool.is_some() {
                        self.build.cancel();
                    }
                    match self.tool {
                        Some(m) => println!(
                            "sidebar: {m:?} mode (left click on a structure, right click leaves)"
                        ),
                        None => println!("sidebar: mode off"),
                    }
                }
                Action::LeaveMode => self.tool = None,
                Action::ChooseStructure(kind) => {
                    self.tool = None;
                    if self.build.choose_kind(kind) {
                        println!(
                            "sidebar: build {} (left click places it)",
                            self.build.name_of(kind)
                        );
                    }
                }
                Action::PutAway => self.build.cancel(),
                Action::NothingToCancel => self.refuse_cancel(),
                Action::Send(command) => {
                    match &command {
                        sf_sim::Command::QueueUnit { kind, .. } => {
                            println!("sidebar: queue {}", self.build.name_of(*kind));
                        }
                        sf_sim::Command::CancelUnit { index, .. } => {
                            println!("sidebar: cancel the unit in place {index}");
                        }
                        sf_sim::Command::SetRepeat { on, .. } => {
                            println!("sidebar: repeat {}", if *on { "on" } else { "off" });
                        }
                        _ => {}
                    }
                    commands::issue(&self.sim, command);
                }
            }
        }
    }

    /// Nothing to cancel, seen by the game itself (no command is sent).
    fn refuse_cancel(&mut self) {
        let now_ms = self.now_ms();
        let announcer = (self.options.scene == Scene::Match).then_some(&mut self.announcer);
        self.queue_notice
            .say(sf_sim::ProductionError::NothingToCancel, now_ms, announcer);
    }

    /// The credits of the local player and whether one of its builds waits for them (WP7.4).
    fn money_hud(&self) -> Option<crate::money_view::MoneyHud> {
        // Without the sidebar the credits would stand alone in the corner; a replay shows none (WP13.2b).
        if self.replay.is_some() {
            return None;
        }
        let player = commands::LOCAL_PLAYER;
        Some(crate::money_view::MoneyHud {
            credits: self.snap.credits_of(player)?,
            waiting: self.snap.waits_for_money(player),
        })
    }

    /// The build line of the notice strip: the chosen structure and the verdict of the ghost, or the
    /// last refusal for a few seconds.
    fn build_line(&self, now: Instant) -> Option<String> {
        if let Some(aiming) = &self.aim {
            let words = &crate::hud_layout::shipped_look().words.commands;
            return Some(match aiming.what {
                Aim::Attack => words.attack.hint.clone(),
                Aim::Guard => words.guard.hint.clone(),
                Aim::Fire => words.fire.hint.clone(),
                Aim::Rally => words.rally.hint.clone(),
            });
        }
        if let Some(mode) = self.tool {
            let look = crate::repair_view::shipped_look();
            return Some(match mode {
                crate::repair_mode::ToolMode::Repair => look.hint_repair.clone(),
                crate::repair_mode::ToolMode::Sell => look.hint_sell.clone(),
            });
        }
        let chosen = self.build.chosen()?;
        let name = self.build.name_of(chosen.kind);
        if let Some((words, at)) = &self.refusal
            && now.duration_since(*at) < Duration::from_secs(4)
        {
            return Some(format!("Build {name}: refused, {words}"));
        }
        let verdict = match self.snap.ghost() {
            Some(g) if g.query.kind == chosen.kind => {
                placement_view::refusal_words(&g.preview, &|c| self.snap.is_visible(c), &|k| {
                    self.build.name_of(k)
                })
            }
            _ => "move the cursor over the ground".to_owned(),
        };
        Some(format!("Build {name}: {verdict}"))
    }

    /// The ghost of the structure being placed, drawn from the simulation's answer on the UI's
    /// world layer (WP6.2, [`crate::placement_view`]).
    fn draw_ghost(&mut self) {
        if !self.build.is_active() {
            return;
        }
        let snap = Arc::clone(&self.snap);
        let Some(answer) = snap.ghost() else { return };
        let (width, height) = self.viewport;
        let frame = GhostFrame {
            view_proj: self.camera.view_proj(),
            viewport: [width as f32, height as f32],
            ui_scale: self.hud.scale(),
        };
        let ground = &self.ground;
        let terrain = |x: f32, z: f32| ground.height(f64::from(x), f64::from(z)) as f32;
        let mut layer = self.hud.world_layer();
        placement_view::draw_ghost(&mut layer, &frame, &terrain, answer, &|c| {
            snap.is_visible(c)
        });
    }

    /// The progress bars of the structures under construction (WP6.3), from the snapshot's state.
    fn draw_construction_bars(&mut self) {
        if self.snap.constructions().is_empty() {
            return;
        }
        let snap = Arc::clone(&self.snap);
        let (width, height) = self.viewport;
        let frame = GhostFrame {
            view_proj: self.camera.view_proj(),
            viewport: [width as f32, height as f32],
            ui_scale: self.hud.scale(),
        };
        let ground = &self.ground;
        let terrain = |x: f32, z: f32| ground.height(f64::from(x), f64::from(z)) as f32;
        let mut layer = self.hud.world_layer();
        construction_view::draw_for(&mut layer, &frame, &terrain, &snap, &self.looks);
    }

    /// The repair signs and the sale bars (WP6.6), from the snapshot's state.
    fn draw_repair_marks(&mut self) {
        if self.snap.repairs().is_empty() && self.snap.sales().is_empty() {
            return;
        }
        let snap = Arc::clone(&self.snap);
        let (width, height) = self.viewport;
        let frame = GhostFrame {
            view_proj: self.camera.view_proj(),
            viewport: [width as f32, height as f32],
            ui_scale: self.hud.scale(),
        };
        let ground = &self.ground;
        let terrain = |x: f32, z: f32| ground.height(f64::from(x), f64::from(z)) as f32;
        let mut layer = self.hud.world_layer();
        crate::repair_view::draw(
            &mut layer,
            &frame,
            &terrain,
            &snap,
            crate::repair_view::shipped_look(),
        );
    }

    /// The debug view of shroud and fog (WP8.1), from the snapshot's bitsets of the local player.
    /// Off unless the checkbox of the F1 panel or `--debug-fog` asks for it, and drawing nothing in a
    /// world without vision rules.
    fn draw_fog_debug(&mut self) {
        if !self.debug.state.fog || self.snap.fog_version().is_none() {
            return;
        }
        let snap = Arc::clone(&self.snap);
        let (width, height) = self.viewport;
        let frame = GhostFrame {
            view_proj: self.camera.view_proj(),
            viewport: [width as f32, height as f32],
            ui_scale: self.hud.scale(),
        };
        let ground = &self.ground;
        let terrain = |x: f32, z: f32| ground.height(f64::from(x), f64::from(z)) as f32;
        let mut layer = self.hud.world_layer();
        crate::vision_view::draw_debug(
            &mut layer,
            &frame,
            &terrain,
            &snap,
            crate::vision_view::shipped_look(),
        );
    }

    /// The fill bars of the structures that store ore (WP7.3), from the snapshot's state.
    fn draw_storage_bars(&mut self) {
        if self.snap.stores().is_empty() {
            return;
        }
        let snap = Arc::clone(&self.snap);
        let (width, height) = self.viewport;
        let frame = GhostFrame {
            view_proj: self.camera.view_proj(),
            viewport: [width as f32, height as f32],
            ui_scale: self.hud.scale(),
        };
        let ground = &self.ground;
        let terrain = |x: f32, z: f32| ground.height(f64::from(x), f64::from(z)) as f32;
        let mut layer = self.hud.world_layer();
        crate::storage_view::draw_bars(
            &mut layer,
            &frame,
            &terrain,
            &snap,
            crate::storage_view::shipped_look(),
        );
    }

    /// The units the selected factory offers the local player, ascending by kind.
    fn production_menu(&self, function: sf_sim::BuildingFunction) -> Vec<sf_sim::Kind> {
        self.snap
            .menu()
            .units_for(function, sf_data::units::Faction::Meridian.bit())
            .into_iter()
            .filter(|&k| self.catalog.as_ref().is_none_or(|c| c.offers(k)))
            .collect()
    }

    /// Production by key (WP6.5, [`crate::production_view`]): with a factory selected, U adds
    /// the unit on offer to its queue, I picks the next unit on offer, O takes the last one out
    /// and G sets the rally point of every selected factory that stands to the cell under the cursor. The simulation checks every one
    /// again and says a refusal on the console.
    fn handle_production(&mut self, keys: &Keys) {
        let Some((factory, function)) =
            crate::production_view::selected_factory(&self.snap, &self.selection)
        else {
            return;
        };
        let actions = keys.actions();
        // A command button does what its key does.
        let clicked = self.command.and_then(CommandButton::action);
        let asked = |action: Action| actions.pressed(action) || clicked == Some(action);
        let menu = self.production_menu(function);
        if asked(Action::ProduceCycle) && !menu.is_empty() {
            self.produce_pick = (self.produce_pick + 1) % menu.len();
        }
        let pick = crate::production_view::menu_pick(&menu, self.produce_pick);
        if asked(Action::ProduceQueue)
            && let Some(kind) = pick
        {
            println!("production: queue {}", self.build.name_of(kind));
            commands::issue(&self.sim, sf_sim::Command::QueueUnit { factory, kind });
        }
        if asked(Action::ProduceCancel) {
            match crate::queue_notice::cancel_last(&self.snap, factory) {
                Some(command) => commands::issue(&self.sim, command),
                None => self.refuse_cancel(),
            }
        }
        if actions.pressed(Action::RallySet) {
            self.set_rally(keys);
        }
    }

    /// Sets the rally point of the selected factories that stand to the cell under the cursor (the key and the
    /// button, [`crate::rally::set_all`]); whether there was one.
    fn set_rally(&self, keys: &Keys) -> bool {
        let cursor = self
            .hover_at
            .or_else(|| keys.input().cursor().map(|(x, y)| (x as f32, y as f32)));
        let Some(cell) = self.cell_under(cursor) else {
            return false;
        };
        let all = crate::rally::set_all(&self.snap, &self.selection, cell);
        let any = !all.is_empty();
        for command in all {
            commands::issue(&self.sim, command);
        }
        any
    }

    /// The selection panel of this frame (WP11.17i part two): the picture, name and health of what is
    /// selected, a group's pictures, a factory's queue. Not in a replay (nobody selects there).
    fn selection_panel(&self) -> Option<crate::selection_panel::Panel> {
        if self.replay.is_some() {
            return None;
        }
        crate::selection_panel::build(
            &self.snap,
            &self.selection,
            &crate::hud_layout::shipped_look().words,
            &|k| self.build.name_of(k),
            &|owner| {
                let faction = crate::sandbox::faction_of_owner(owner.0)?;
                let colour = self.instancer.style().srgb(owner.0);
                let tint = crate::sidebar_pictures::tint(colour, self.light.params());
                Some(crate::selection_panel::Livery { faction, tint })
            },
        )
    }

    /// The lines of the queue readout of the selected factory (WP6.5), the one `panel` shows.
    fn production_lines(
        &self,
        panel: Option<&crate::selection_panel::Panel>,
    ) -> Vec<crate::production_view::Line> {
        let Some(crate::selection_panel::Panel::One(one)) = panel else {
            return Vec::new();
        };
        let selected = crate::production_view::selected_factory(&self.snap, &self.selection);
        let (Some(queue), Some((_, function))) = (&one.queue, selected) else {
            return Vec::new();
        };
        let menu = self.production_menu(function);
        let next = crate::production_view::menu_pick(&menu, self.produce_pick).and_then(|k| {
            let (cost, ticks) = self.snap.menu().price_of(k)?;
            Some((self.build.name_of(k), cost, ticks))
        });
        let next = next.as_ref().map(|(n, c, t)| (n.as_str(), *c, *t));
        crate::production_view::factory_lines(&one.name, one.state.as_deref(), queue, next)
    }

    /// The progress bars under the factories and the rally flags (WP6.5).
    fn draw_production(&mut self) {
        if self.snap.factories().is_empty() {
            return;
        }
        let snap = Arc::clone(&self.snap);
        let (width, height) = self.viewport;
        let frame = GhostFrame {
            view_proj: self.camera.view_proj(),
            viewport: [width as f32, height as f32],
            ui_scale: self.hud.scale(),
        };
        let selected: Vec<sf_sim::EntityId> =
            crate::rally::selected_factories(&snap, &self.selection)
                .map(|(id, _)| id)
                .collect();
        let ground = &self.ground;
        let terrain = |x: f32, z: f32| ground.height(f64::from(x), f64::from(z)) as f32;
        let mut layer = self.hud.world_layer();
        let look = crate::production_view::shipped_look();
        crate::production_view::draw_bars(&mut layer, &frame, &terrain, &snap, look);
        // The line first, so that the flag stands on top of its end.
        crate::production_view::draw_rally_lines(
            &mut layer, &frame, &terrain, &snap, &selected, look,
        );
        crate::production_view::draw_rally_flags(
            &mut layer, &frame, &terrain, &snap, &selected, look,
        );
    }

    /// Replace the camera with one built from `config`, keeping where it
    /// looks, how far it is zoomed and the terrain it picks against (the
    /// camera has no setter for its tunables; they only change here, from the
    /// debug panel).
    fn apply_camera_config(&mut self, config: CameraConfig) {
        self.camera = self.camera.with_config(config);
        self.camera.set_viewport(self.viewport.0, self.viewport.1);
    }

    /// The sun shadow to draw (WP11.11c): the one of the light in force, or `None` when switched off.
    fn sun_shadow(&self) -> Option<sf_render::sun_shadow::SunShadow> {
        self.sun_shadows.then(|| self.light.sun_shadow())
    }

    /// What the F1 panels show this frame.
    fn panel_data(&self, ctx: &Context) -> PanelData {
        let stats = ctx.frame_stats();
        PanelData {
            frame_ms: stats
                .frames()
                .map(|d| (d.as_secs_f64() * 1e3) as f32)
                .collect(),
            summary: stats.summary(),
            draw: self
                .renderer
                .as_ref()
                .map(Renderer::draw_stats)
                .unwrap_or_default(),
            instances: self.stats,
            units: self.unit_view.clone(),
            sim_tick: self.snap.tick().0,
            checksum: self.snap.checksum(),
            entities: self.snap.len(),
            shown_units: self.snap.shown_count(),
            sim: self.sim_panel(),
            ra_status: self.audio.as_ref().map(AudioSystem::original_audio_status),
            ra_catalog: self
                .audio
                .as_ref()
                .and_then(AudioSystem::original_audio_catalog),
            ra_play_error: self.ra_play_error.clone(),
            gpu: self.gpu_passes,
            grade: self.grade.name().to_owned(),
            light: self.light.name().to_owned(),
            sun_shadows: self.sun_shadows,
            msaa: self.msaa,
            storage: self
                .snap
                .storage()
                .iter()
                .map(|&(p, stored, cap)| crate::storage_view::readout(p.0, stored, cap))
                .collect(),
        }
    }

    /// The newest snapshot of the sim, once per frame (the only place the
    /// main thread asks the sim thread for anything). A snapshot of a new
    /// tick goes to the instancer, as `fixed_update` used to do; the same one
    /// again (the sim is slower than the frames) changes nothing.
    fn pull_snapshot(&mut self, now: Instant) {
        let fresh = self.sim.latest();
        // A held replay publishes the same tick anew when the viewer chooses another fog (WP13.2b). That snapshot
        // has the deaths of the tick the picture has already: the motions are read again (what is seen changed), the
        // deaths are not (a death would start its animation twice).
        let view_only = fresh.tick() == self.snap.tick();
        if view_only && fresh.watching() == self.snap.watching() {
            return;
        }
        let advanced = fresh.tick().0.saturating_sub(self.snap.tick().0);
        self.ticks = self
            .ticks
            .saturating_add(u32::try_from(advanced).unwrap_or(u32::MAX));
        self.snap = fresh;
        self.sync_watch();
        if !self.snap.pace().lag.is_zero() {
            self.behind_seen = Some(now);
        }
        // Once per tick the fixed-point positions (cells) are converted to f32
        // metres and bucketed by map tile.
        let started = Instant::now();
        self.ghosts.update(&self.snap, &self.looks);
        take_props(&self.sim, &mut self.props);
        self.props.update(&self.snap, &self.looks);
        self.dress.update(&self.snap);
        self.bridges.update(&self.snap);
        let looks = &self.looks;
        // The skinned units' animation state (WP11.7e-2) reads the same motions on their way in.
        let clock = self.anims.clock_at(self.snap.tick().0, 0.0);
        self.anims.feed_deaths(
            &mut self.instancer,
            scene_motions_with(looks, &self.snap, &self.ghosts, Some(&self.props))
                .chain(self.dress.motions().iter().copied())
                .chain(self.bridges.motions().iter().copied()),
            deaths_for_feed(view_only, self.snap.deaths()),
            clock,
        );
        self.tick_ms.push(started.elapsed());
        self.sync_fog();
        self.show_ore();
    }

    /// Gives the terrain and the minimap the fog of the newest snapshot when its version is not the one
    /// they show (WP8.3, WP8.4), and takes it off when the world has no vision rules. Nothing happens
    /// before the renderer exists, and a snapshot of the version already shown costs one comparison.
    fn sync_fog(&mut self) {
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        let current = self.snap.fog_version();
        let (w, h) = self.snap.map_size();
        let (visible, explored) = self.snap.fog_words();
        crate::fog_view::sync_terrain(renderer, &self.snap, &mut self.fog_applied.terrain);
        match crate::fog_view::fog_step(self.fog_applied.minimap, current) {
            crate::fog_view::FogStep::Keep => {}
            crate::fog_view::FogStep::Upload(v) => {
                let started = Instant::now();
                let states = sf_ui::fog_states(w, h, visible, explored);
                self.hud.set_minimap_fog(Some(&states));
                self.fog_applied.minimap = Some(v);
                self.fog_ms.push(started.elapsed());
            }
            crate::fog_view::FogStep::Clear => {
                self.hud.set_minimap_fog(None);
                self.fog_applied.minimap = None;
            }
        }
    }

    /// Draw the ore cells whose fill level changed, on the terrain and on the minimap (WP7.1).
    /// Nothing happens before the renderer exists; the first call after it does draws every
    /// cell.
    fn show_ore(&mut self) {
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        let changes = self.ore_view.changes(&self.snap);
        if changes.is_empty() {
            return;
        }
        renderer.update_resource_levels(&changes);
        self.hud.set_minimap_ore(&self.ore_view.shares(&changes));
    }

    /// The sim thread's numbers for the F1 panel.
    fn sim_panel(&self) -> SimPanel {
        let counters = self.sim.counters();
        let last = self.sim.tick_ms_since(
            usize::try_from(counters.ticks)
                .unwrap_or(usize::MAX)
                .saturating_sub(20),
        );
        let pace = self.snap.pace();
        let (fx, pool) = (self.fx.counters(), self.fx.pool_stats());
        SimPanel {
            tick_ms: pace.step.as_secs_f32() * 1e3,
            slowest_ms: last.iter().copied().fold(0.0, f64::max) as f32,
            behind: self
                .behind_seen
                .is_some_and(|t| t.elapsed() < Duration::from_secs(1)),
            lag_ms: pace.lag.as_secs_f32() * 1e3,
            clock_resets: counters.clock_resets,
            late_commands: counters.late_commands,
            late_publishes: counters.late_publishes,
            stopped: !self.sim.is_running(),
            fx_recorded: counters.fx_recorded,
            fx_dropped: counters.fx_dropped,
            fx_unresolved: counters.fx_unresolved,
            fx_expired: fx.expired,
            fx_pending: fx.pending,
            particles: pool.alive,
            particle_cap: self.fx.limits().max_particles,
            particles_peak: pool.peak,
            particles_dropped: pool.dropped,
            smoke_refused: pool.smoke_refused,
            effect_instances: fx.instances,
            tracer_dots: fx.tracer_dots,
        }
    }

    /// Sound browser: play the entry whose button was clicked (one short
    /// AUD decode, on click only).
    fn play_browser_sound(&mut self, catalog: Option<&sf_audio::ra::Catalog>) {
        let Some((a, e)) = self.debug.state.ra_play.take() else {
            return;
        };
        let entry = catalog.and_then(|c| c.archives.get(a)?.entries.get(e));
        if let (Some(entry), Some(audio)) = (entry, &mut self.audio) {
            self.ra_play_error = audio.play_original_entry(entry).err();
        }
    }

    /// F1 handling, the panel pass and the terrain debug view. While the
    /// panels are hidden the egui pass does not run at all.
    fn update_debug_ui(&mut self, ctx: &Context) {
        if ctx.actions().pressed(Action::ToggleIcons) {
            self.icons_on = !self.icons_on;
            println!(
                "strategic icons: {}",
                if self.icons_on { "on" } else { "off" }
            );
        }
        if ctx.actions().pressed(Action::ToggleDebug) {
            let visible = self.debug.toggle();
            println!("debug panels: {}", if visible { "on" } else { "off" });
            if !visible && let Some(renderer) = &mut self.renderer {
                renderer.clear_overlay();
            }
        }
        // The colour grade (WP11.11a) and light (WP11.11b): panel buttons and pending hot-reloads (WP1.17).
        let mut grade_changed = std::mem::take(&mut self.debug.state.grade_next);
        if grade_changed {
            self.grade.cycle();
            println!("colour grade: {}", self.grade.name());
        }
        let mut light_changed = std::mem::take(&mut self.debug.state.light_next);
        if light_changed {
            self.light.cycle();
            println!("light: {}", self.light.name());
        }
        let pending = std::mem::take(&mut self.pending_looks);
        for (target, path) in pending {
            use crate::look_reload::{Change, Target};
            let text = match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("sf_game: cannot read {}: {e}", path.display());
                    continue;
                }
            };
            match target {
                Target::Grade => match self.grade.reload(&text) {
                    Ok(()) => {
                        println!(
                            "colour grade: reloaded grade_look.ron ({})",
                            self.grade.name()
                        );
                        grade_changed = true;
                    }
                    Err(e) => {
                        eprintln!("sf_game: grade_look.ron rejected, keeping the old one: {e}")
                    }
                },
                Target::Light => match self.light.reload(&text, self.grade.look()) {
                    Ok(()) => {
                        println!("light: reloaded light_look.ron ({})", self.light.name());
                        light_changed = true;
                    }
                    Err(e) => {
                        eprintln!("sf_game: light_look.ron rejected, keeping the old one: {e}")
                    }
                },
                Target::HudMaterial => match crate::hud_material::reload(&text) {
                    Ok(()) => println!("look reloaded: {}", path.display()),
                    Err(e) => {
                        eprintln!("sf_game: hud_material.ron rejected, keeping the old one: {e}")
                    }
                },
                Target::Radar => match crate::radar_look::reload(&text) {
                    Ok(()) => println!("look reloaded: {}", path.display()),
                    Err(e) => {
                        eprintln!("sf_game: radar_look.ron rejected, keeping the old one: {e}")
                    }
                },
                Target::Dress => match sf_render::ground_dress::Dress::parse(&text) {
                    Ok(mut dress) => {
                        dress.enabled &= self.options.dress;
                        self.dress.replace(dress);
                        println!("look reloaded: {}", path.display());
                    }
                    Err(e) => {
                        eprintln!("sf_game: ground_dress.ron rejected, keeping the old one: {e}")
                    }
                },
                other => match self.reload_looks.take(other, &text) {
                    Ok(Change::EffectsDust(effects)) => match self.fx.set_dust(&effects) {
                        Ok(()) => {
                            println!("effects.ron: only the dust block reloads");
                        }
                        Err(e) => eprintln!("sf_game: effects.ron dust rejected: {e}"),
                    },
                    Ok(Change::Smoke(look)) => {
                        let assets = ctx.assets().root();
                        if look.enabled && self.options.smoke {
                            let (book, why) = sf_render::smoke::Flipbook::load(&look, assets);
                            self.fx.set_soft_smoke(Some((look.clone(), book.frames)));
                            self.smoke = Some((look, book));
                            self.smoke_note = why;
                        } else {
                            self.fx.set_soft_smoke(None);
                            self.smoke = None;
                            self.smoke_note = None;
                        }
                        if let Some(mut renderer) = self.renderer.take() {
                            self.hand_smoke_flipbook(&mut renderer);
                            self.renderer = Some(renderer);
                        }
                        println!("look reloaded: {}", path.display());
                    }
                    Ok(Change::Decal(look)) => {
                        let mut look = *look;
                        let assets = ctx.assets().root();
                        look.enabled = look.enabled && self.options.decals;
                        if self.options.decals_full {
                            look.tracks.lifetime_s = 3600.0;
                            look.tracks.fade_s = 0.0;
                        }
                        let (atlas, why) = sf_render::decal::DecalAtlas::load(&look, assets);
                        self.decals = crate::decal_feed::DecalFeed::new(&look, &atlas);
                        self.decal_note = why;
                        // The ground is trodden anew by the new numbers.
                        let dressing = self.wear.dressing();
                        self.wear = Self::make_wear(&look.wear, &self.map, &dressing);
                        if let Some(renderer) = &mut self.renderer {
                            renderer.fill_terrain_wear(0);
                        }
                        if let Some(mut renderer) = self.renderer.take() {
                            self.hand_decal_atlas(&mut renderer);
                            self.renderer = Some(renderer);
                        }
                        println!("look reloaded: {} (ground decals cleared)", path.display());
                    }
                    Ok(Change::Shadow(look)) => {
                        self.instancer.set_shadow_look(look);
                        println!("look reloaded: {}", path.display());
                    }
                    Ok(Change::Gizmos(look)) => {
                        // The CPU buffer's capacity follows the reloaded `max_lines` at once, not
                        // only on the next frame it happens to clear and refill at the new size.
                        self.gizmos.cap = look.gizmos.max_lines as usize;
                        println!("look reloaded: {}", path.display());
                    }
                    Ok(change) => {
                        if let Some(renderer) = &mut self.renderer
                            && let Err(e) = crate::look_reload::apply_to_renderer(
                                &change,
                                renderer,
                                &self.light,
                                &self.options,
                            )
                        {
                            eprintln!(
                                "sf_game: {} rejected by renderer, keeping old: {e}",
                                path.display()
                            );
                            continue;
                        }
                        println!("look reloaded: {}", path.display());
                    }
                    Err(e) => {
                        eprintln!(
                            "sf_game: {} rejected, keeping the old one: {e}",
                            path.display()
                        )
                    }
                },
            }
        }
        if light_changed && !self.grade_pinned && self.grade.choose(self.light.grade_name()) {
            println!("colour grade: {} (of the light)", self.grade.name());
            grade_changed = true;
        }
        // The sun shadow (WP11.11c): the panel's switch.
        let shadows_switched = std::mem::take(&mut self.debug.state.shadows_toggle);
        if shadows_switched {
            self.sun_shadows = !self.sun_shadows;
            println!(
                "sun shadows: {}",
                if self.sun_shadows { "on" } else { "off" }
            );
        }
        let sun_shadow = self.sun_shadow();
        // MSAA (WP11.11d): the panel's switch between off and 4x.
        let msaa_switched = std::mem::take(&mut self.debug.state.msaa_toggle);
        if msaa_switched {
            self.msaa = if self.msaa > 1 { 1 } else { 4 };
        }
        if let Some(renderer) = &mut self.renderer {
            if msaa_switched {
                // An adapter that cannot do the count answers with the one in force.
                self.msaa = renderer.set_msaa(self.msaa);
                println!("msaa: {}", self.msaa);
            }
            if grade_changed {
                renderer.set_grade(*self.grade.params());
            }
            if light_changed {
                renderer.set_lighting(self.light.lighting());
                renderer.set_haze_light(self.light.haze_colours());
                renderer.set_flash(self.light.flash());
                renderer.set_bloom_light(self.light.bloom_light());
            }
            if light_changed || shadows_switched {
                renderer.set_sun_shadow(sun_shadow);
            }
        }
        let mut camera_changed = None;
        if self.debug.visible() {
            // Show what the camera really has (it may have been reset).
            self.debug.state.camera = *self.camera.config();
            let data = self.panel_data(ctx);
            if let Some((frame, changed)) = self.debug.frame(ctx.window(), &data) {
                if let Some(renderer) = &mut self.renderer {
                    renderer.set_overlay(frame);
                } else {
                    // Nothing to paint on; the deltas must still be consumed.
                    let mut textures = frame.textures_delta;
                    textures.clear();
                }
                if changed {
                    camera_changed = Some(self.debug.state.camera);
                }
            }
            self.play_browser_sound(data.ra_catalog.as_deref());
        }
        if let Some(config) = camera_changed {
            self.apply_camera_config(config);
        }
        if let Some(renderer) = &mut self.renderer {
            let state = &self.debug.state;
            renderer.set_debug_view(DebugView {
                lod_tint: state.lod_tint,
                grid_alpha: if state.grid {
                    DebugView::grid_alpha_for_distance(self.camera.distance())
                } else {
                    0.0
                },
                cells: state.grid,
            });
            // The overlay's occupancy: once per sim tick, only while it is on.
            if !state.grid {
                self.cells_tick = None;
            } else if self.cells_tick != Some(self.snap.tick()) {
                self.cells_tick = Some(self.snap.tick());
                let snap = &self.snap;
                renderer.update_cell_occupancy(
                    crate::cell_overlay::unit_cells(snap),
                    snap.structure_cells().iter().copied(),
                );
            }
        }
    }
}

impl Runner {
    /// Build this frame's models and icons (level of detail per unit, the
    /// icon band and the far-zoom scales by zoom), pick the unit under the cursor in what was built
    /// and highlight it. A click on it selects it ([`Runner::handle_selection`]).
    fn build_units(&mut self, alpha: f32, clock: f64, cursor: Option<(f32, f32)>) {
        self.apply_loads();
        let view_proj = self.camera.view_proj();
        let (width, height) = self.viewport;
        let frustum = Frustum::from_view_proj(view_proj);
        let eye = EyeView::from_view_proj(view_proj, height as f32);
        let scale = self.hud.scale();
        let icons = *self.instancer.icon_config();
        let distance = self.camera.distance() as f32;
        let zoom = self.camera.zoom() as f32;
        // Models at every zoom; the icons over them in the far band; the models
        // larger toward the far end, the structures less than the units (camera.ron, `zoom`).
        let (blend, model_scale, structure_scale) = match self.debug.state.unit_display {
            UnitDisplay::Auto => (
                self.zoom_bands.blend_toggled(zoom, self.icons_on),
                self.zoom_bands.model_scale(zoom),
                self.zoom_bands.structure_scale(zoom),
            ),
            UnitDisplay::Models => (
                Blend::MODELS,
                self.zoom_bands.model_scale(zoom),
                self.zoom_bands.structure_scale(zoom),
            ),
            UnitDisplay::Icons => (Blend::ICONS, 1.0, 1.0),
        };

        // Cull by tile, interpolate, put the units on the ground, choose the
        // level of detail and the model or icon.
        let started = Instant::now();
        let ground = &self.ground;
        self.stats = self.instancer.build_frame_on(
            &{
                let view = FrameView::new(&frustum, alpha, eye, blend, scale)
                    .with_model_scale(model_scale)
                    .with_structure_scale(structure_scale);
                // Without a skinned model in the game the instancer is not asked about animation.
                if self.anims.active() {
                    view.with_anim_clock(&self.anims, clock)
                } else {
                    view
                }
            },
            ground.as_ref(),
        );
        self.build_ms.push(started.elapsed());

        // Hover: the model's box up close, the icon's quad far away. A model
        // behind terrain that the cursor ray meets first is hidden by it.
        let started = Instant::now();
        let size = [width as f32, height as f32];
        self.hovered = cursor.and_then(|(x, y)| {
            let query = PickQuery::new([x, y], view_proj, size).with_ground(&**ground);
            self.instancer.pick(&query)
        });
        if let Some(pick) = &self.hovered {
            self.instancer.highlight(pick);
        }
        self.pick_ms.push(started.elapsed());

        let hovered = self.hovered.as_ref().map(|p| {
            let view = self.snap.get(selection_view::entity_of(p.id));
            let owner = view.map(|v| v.owner.0);
            // The role's name and its hit points (current and full) for an
            // entity the simulation made from the unit definitions.
            let kind = view.map_or_else(String::new, |v| self.looks.name_of(&v));
            let hp = view.filter(|v| v.has_stats).map(|v| {
                let full = self.snap.stats_of(v.id).map_or(v.hp, |s| s.hp);
                (v.hp, full)
            });
            HoveredUnit {
                id: p.id.to_string(),
                kind,
                hp,
                via: match p.via {
                    PickVia::Model => "model",
                    PickVia::Icon => "icon",
                },
                player: owner.map_or_else(String::new, |o| {
                    self.instancer.style().color_name(o).to_owned()
                }),
                distance: p.distance,
                order: view
                    .and_then(|v| self.snap.order_of(v.id))
                    .map_or_else(String::new, |o| order_text(o, &self.snap)),
            }
        });
        self.unit_view = UnitView {
            icon_alpha: blend.icon(),
            effects_weight: sf_render::effects_weight(blend),
            model_scale,
            icons_from_zoom: self.zoom_bands.icons_from,
            zoom,
            distance,
            reference_px: icons.reference_px(eye.focal_px, distance),
            ui_scale: scale,
            hovered,
        };
    }

    /// The running gear of the vehicles (WP11.11o): once a sim tick the book takes the step of every unit
    /// whose model has gear data (the metres it drove along its facing, the turn, whether it mines), and
    /// the instancer is given the phases, which it interpolates with the frame's `alpha`. Before the
    /// frame is built. A paused game shows the same tick, so nothing runs.
    fn apply_gear(&mut self) {
        let tick = self.snap.tick().0;
        self.instancer.set_gear_max_lod(self.gear.look().max_lod);
        if !self.gear.is_due(tick) {
            return;
        }
        let instancer = &self.instancer;
        let (snap, looks, look) = (&self.snap, &self.looks, self.gear.look().clone());
        let steps = snap
            .views()
            .iter()
            .enumerate()
            .filter(|&(i, v)| {
                v.has_stats && !snap.is_structure_at(i) && snap.view_shown(i) && {
                    instancer.shape_has_gear(looks.shape_of(v))
                }
            })
            .map(|(_, v)| {
                let shape = looks.shape_of(v);
                let name = looks.roster().and_then(|r| r.name_of(v.kind)).unwrap_or("");
                let width = instancer.model_width(shape);
                let motion =
                    Motion::from_fixed(shape, 0, v.prev_pos, v.pos, v.prev_facing, v.facing);
                crate::gear_book::GearStep::of(
                    &motion,
                    v.id.index(),
                    v.id.generation(),
                    look.gauge_m(name, width),
                    snap.is_mining(v.id),
                )
            });
        self.gear.advance(tick, steps);
        self.instancer
            .set_gear_phases(self.gear.phases().iter().copied());
    }

    /// The barrels still sliding back from earlier shots are drawn this far back at `clock` (WP11.8b);
    /// the muzzle anchors the effects ask for follow them. Before the frame is built.
    fn apply_recoils(&mut self, clock: f64) {
        // A slot that was recoiling can be a wreck's slot by now (the entity list shrank): wrecks do not recoil.
        let first_wreck = crate::looks::first_wreck_slot(&self.snap);
        self.instancer.set_recoils(
            self.recoils
                .offsets(clock)
                .iter()
                .copied()
                .filter(|&(slot, _)| slot < first_wreck),
        );
    }

    /// The ore in the bins of the harvesters is drawn as full as the snapshot says. First thing in `build_units`.
    fn apply_loads(&mut self) {
        self.instancer
            .set_loads(crate::cargo_view::loads(&self.snap));
    }

    /// The shots the effects showed this frame start their shooters' recoil at `clock` (WP11.8b). After
    /// the effects of the frame are built.
    fn note_recoils(&mut self, clock: f64) {
        self.recoils.on_fire(
            self.fx.shown(),
            crate::looks::first_wreck_slot(&self.snap),
            clock,
        );
    }

    /// The decals of a new game: the look of `decal_look.ron` (off with `--decals off`), the atlas of
    /// the files it names or the placeholder, and why it is the placeholder when a file was named
    /// (WP11.11e). `--decals-full` makes the tracks last an hour so that a benchmark keeps them full.
    fn make_decals(
        base: &sf_data::decal_look::DecalLook,
        options: &Options,
        assets: &std::path::Path,
    ) -> (crate::decal_feed::DecalFeed, Option<String>) {
        let mut look = base.clone();
        look.enabled = look.enabled && options.decals;
        if options.decals_full {
            look.tracks.lifetime_s = 3600.0;
            look.tracks.fade_s = 0.0;
        }
        let (atlas, why) = sf_render::decal::DecalAtlas::load(&look, assets);
        (crate::decal_feed::DecalFeed::new(&look, &atlas), why)
    }

    /// The ground worn by use of a new game (WP11.18c2): the `wear` block of `decal_look.ron`.
    fn make_wear(
        look: &sf_data::decal_look::Wear,
        map: &Map,
        dressing: &crate::matchplay::Dressing,
    ) -> crate::wear_feed::WearFeed {
        let mut wear = crate::wear_feed::WearFeed::new(look, &UnitDefs::embedded());
        wear.start(map, dressing);
        wear
    }

    /// This frame's wear of the ground (WP11.18c2): what the snapshot shows, into the wear map of the terrain.
    fn wear_ground(&mut self) {
        // Without its tiles, or on a map without terrain types, the ground shows no wear.
        if self.terrain_splat.is_none() || self.map.terrain().is_none() {
            return;
        }
        if let Some(renderer) = &mut self.renderer {
            if self.wear.starts_anew(&self.snap) {
                // All at once: square by square the ground of the other sight would show for a while.
                renderer.fill_terrain_wear(0);
            }
            self.wear.frame(&self.snap, &mut |rect, wear, ruts| {
                renderer.write_terrain_use_rect(rect, wear, ruts);
            });
        }
    }

    /// The soft smoke of a new game (WP11.11f): the look of `smoke_look.ron` (off with `--smoke off`) and the
    /// flipbook it names under the assets, or the placeholder and the reason. `None` when it is off.
    fn make_smoke(
        base: &sf_data::smoke_look::SmokeLook,
        options: &Options,
        assets: &std::path::Path,
    ) -> (
        Option<(sf_data::smoke_look::SmokeLook, sf_render::smoke::Flipbook)>,
        Option<String>,
    ) {
        let look = base.clone();
        if !(look.enabled && options.smoke) {
            return (None, None);
        }
        let (book, why) = sf_render::smoke::Flipbook::load(&look, assets);
        (Some((look, book)), why)
    }

    /// The effects player of a new game: with the soft smoke when there is one.
    fn make_fx(
        smoke: Option<&(sf_data::smoke_look::SmokeLook, sf_render::smoke::Flipbook)>,
        sheet: Option<&sf_render::sprite::SpriteSheet>,
    ) -> FxPlayer {
        let mut fx = FxPlayer::embedded();
        fx.set_soft_smoke(smoke.map(|(look, book)| (look.clone(), book.frames)));
        fx.set_sprites(sheet.and_then(|sheet| {
            let table = sf_data::sprite_table::SpriteTable::embedded();
            crate::fx::SpriteBook::new(&table, &sheet.entries, &UnitDefs::embedded())
                .map_err(|e| eprintln!("sf_game: effect sprites: {e}; puffs and discs instead"))
                .ok()
        }));
        fx
    }

    /// The atlas of the effect sprites (WP11.11q1c), read from the assets; `None` with `--sprites off` or when it cannot be
    /// read, with the reason on the terminal.
    fn make_sprites(
        options: &Options,
        assets: &std::path::Path,
    ) -> Option<sf_render::sprite::SpriteSheet> {
        if !options.sprites {
            return None;
        }
        sf_render::sprite::SpriteSheet::load(assets)
            .map_err(|e| eprintln!("sf_game: effect sprites: {e}; puffs and discs instead"))
            .ok()
    }

    /// Hands the renderer the atlas of the effect sprites (WP11.11q1c): once for a renderer, in the start step behind the
    /// menu. One the GPU does not take turns the fight back into puffs and discs.
    fn hand_sprite_sheet(&mut self, renderer: &mut sf_render::renderer::Renderer) {
        let Some(sheet) = &self.sprite_sheet else {
            return;
        };
        if renderer.has_sprite_sheet() {
            return;
        }
        let began = Instant::now();
        if let Err(e) = renderer.set_sprite_sheet(Some(sheet)) {
            eprintln!("sf_game: effect sprites: {e}; puffs and discs instead");
            self.sprite_sheet = None;
            self.fx.set_sprites(None);
        }
        lap("set_sprite_sheet", began);
    }

    /// Hands the renderer the smoke flipbook (WP11.11f): the first time and for every new renderer scene.
    /// A flipbook the GPU does not take turns the smoke back into flat discs, so none is lost.
    fn hand_smoke_flipbook(&mut self, renderer: &mut sf_render::renderer::Renderer) {
        let Some((look, book)) = &self.smoke else {
            return;
        };
        if let Err(e) = renderer.set_smoke_flipbook(book, look) {
            eprintln!("sf_game: smoke flipbook: {e}; the smoke is flat");
            self.smoke = None;
            self.fx.set_soft_smoke(None);
        }
    }

    /// Hands the renderer the decal atlas (WP11.11e): the first time and for every new renderer scene.
    fn hand_decal_atlas(&self, renderer: &mut sf_render::renderer::Renderer) {
        if !self.decals.book().look().enabled {
            return;
        }
        if let Err(e) = renderer.set_decal_atlas(self.decals.atlas()) {
            eprintln!("sf_game: decal atlas: {e}; no ground decals");
        }
    }

    /// `--decals-full` (a benchmark switch): lays tracks until the ring is full, in a block round the middle
    /// of the map, laid at game time `clock`, so that a measurement has the whole ring on the ground (a run
    /// longer than the tracks' lifetime sees them fade). Once.
    fn fill_decals_for_bench(&mut self, clock: f64) {
        if !self.options.decals_full || self.decals_filled {
            return;
        }
        self.decals_filled = true;
        let (w, h) = (
            f32::from(self.map.width() as u16),
            f32::from(self.map.height() as u16),
        );
        let capacity = self.decals.book().look().tracks.capacity;
        let step = self.decals.book().look().tracks.segment_m * 1.1;
        let (x0, z0) = (w * 0.5 - 24.0, h * 0.5 - 30.0);
        let mut line = 0u32;
        while self.decals.book().tracks().len() < capacity as usize && line < 4096 {
            let key = 1_000_000 + line;
            let z = z0 + (line % 75) as f32 * 0.8;
            for k in 0..=40 {
                let x = x0 + k as f32 * step;
                self.decals
                    .book_mut()
                    .follow(key, [x, z], clock, &*self.ground);
            }
            line += 1;
        }
        println!(
            "decals: {} track pieces laid for the benchmark",
            self.decals.book().tracks().len()
        );
    }

    /// This frame's ground decals (WP11.11e): the events the effects showed, the structures and the
    /// vehicles of the snapshot, at game time `clock`; the live ones go to the renderer. After
    /// `build_effects` (its events), before the upload.
    fn build_decals(&mut self, alpha: f32, clock: f64) {
        if !self.decals.book().look().enabled {
            return;
        }
        self.fill_decals_for_bench(clock);
        let frustum = sf_render::frustum::Frustum::from_view_proj(self.camera.view_proj());
        // WP11.11t: tracks and marks are cut by the zoom (`decal_look.ron` `far_at`).
        self.decals.book_mut().set_zoom(self.camera.zoom() as f32);
        self.decals
            .burns(self.props.take_burns(), clock, &*self.ground);
        let looks = &self.looks;
        let instances = self.decals.frame(
            &self.snap,
            &*self.ground,
            self.fx.shown(),
            alpha,
            clock,
            &|v| crate::decal_feed::leaves_tracks(looks, v),
            Some(&frustum),
        );
        if let Some(renderer) = &mut self.renderer {
            renderer.set_decals(instances);
        }
    }

    /// The clock of the moving water for the frame about to be drawn.
    fn water_time(&self, alpha: f32) -> f64 {
        water_time(
            self.menu.settings().reduce_motion,
            &self.anims,
            self.snap.tick().0,
            alpha,
        )
    }

    /// No grass tuft stands in a structure the player sees (WP11.11j2).
    fn clear_tufts_under_structures(&mut self) {
        if self.terrain_tufts.is_none() {
            return;
        }
        if let Some(renderer) = &mut self.renderer {
            renderer.set_tuft_blockers(self.decals.tuft_blockers(&self.snap));
        }
    }

    /// This frame's particles and tracers (WP5.6a): the events the sim thread queued since the last
    /// frame, the wrecks and the projectiles of the snapshot, at the zoom `build_units` just chose,
    /// handed to the renderer.
    fn build_effects(&mut self, alpha: f32, dt: f32) {
        let view_proj = self.camera.view_proj();
        let (width, height) = self.viewport;
        let eye = EyeView::from_view_proj(view_proj, height as f32);
        self.fx.take(&self.sim);
        let frame = FxFrame {
            view_proj,
            focal_px: eye.focal_px,
            viewport: [width as f32, height as f32],
            // The effects fade out as the zoom goes into the icon band: on the
            // ramp, not on the capped icon opacity, so the strategic band (only the
            // death flash) is still reached.
            model_weight: self.unit_view.effects_weight,
            reference_px: self.unit_view.reference_px,
            icon_px: self.instancer.icon_params().size_px,
            dt,
            alpha,
        };
        // The dust of the props that landed and the smoke of the burning houses (WP11.14j).
        self.fx.prop_effects(&mut self.props, &*self.ground, &frame);
        // The dust behind moving vehicles (WP11.11p): with `--dust off` nothing is done, so the pool's generator
        // is not touched and the picture is the one without dust.
        self.fx.dust_of_frame(
            &crate::fx::DustInput {
                on: self.options.dust,
                crowd: self.options.dust_crowd,
                terrain: self.map.terrain(),
                light: self
                    .light
                    .lighting()
                    .lit(sf_render::glam::Vec3::Y)
                    .to_array(),
            },
            &self.snap,
            &*self.ground,
            &frame,
        );
        let anchors = DrawnAnchors {
            instancer: &self.instancer,
            ground: &*self.ground,
            first_wreck_slot: crate::looks::first_wreck_slot(&self.snap),
        };
        if self.options.smoke_full {
            let (cx, cz) = (
                f32::from(self.map.width() as u16) * 0.5,
                f32::from(self.map.height() as u16) * 0.5,
            );
            let y = self.ground.height(f64::from(cx), f64::from(cz)) as f32 + 2.0;
            if self.fx.bench_fill_smoke([cx, y, cz], 28.0, 1500) > 0 {
                println!("smoke: 1500 puffs placed for the benchmark");
            }
        }
        let terrain = self.map.terrain();
        let scene = crate::fx::FxScene {
            terrain_at: &|x, z| crate::fx::terrain_under(terrain, x, z),
            light: self
                .light
                .lighting()
                .lit(sf_render::glam::Vec3::Y)
                .to_array(),
            flash: self.light.flash(),
        };
        self.fx
            .frame_on(&self.snap, &*self.ground, &anchors, &scene, &frame);
        if let Some(renderer) = &mut self.renderer {
            // The tracer dots are the last of the instances (their own share in the bloom).
            let (instances, first_tracer) = self.fx.instances_and_first_tracer();
            renderer.set_effects_with_tracers(instances, first_tracer);
            renderer.set_ground_effects(self.fx.ground_dust());
            renderer.set_smoke(self.fx.puffs());
            let (sprites, lights) = self.fx.sprites_and_lights();
            renderer.set_sprites(sprites);
            renderer.set_fx_lights(lights);
            if self.options.fx_full {
                let assets = sf_engine::AssetRoot::resolve();
                let ground = self.camera.focus_height() as f32;
                self.fx_load
                    .frame(renderer, assets.root(), self.camera.view_proj(), ground);
            }
        }
    }

    /// The selection feedback of this frame (WP3.3): the selected icons get
    /// their outline (before the icons are uploaded), and the rings, health
    /// bars and drag rectangle go on the UI's world layer. With nothing
    /// selected and no drag it does nothing.
    fn mark_selection(&mut self) {
        let dragging = self.pointer.drag_rect();
        if self.selection.is_empty() && self.selection.inspected().is_none() && dragging.is_none() {
            return;
        }
        let (width, height) = self.viewport;
        let scale = self.hud.scale();
        let frame = FrameGeometry {
            view_proj: self.camera.view_proj(),
            viewport: [width as f32, height as f32],
            ui_scale: scale,
            blend: self.instancer.blend(),
            icon_px: self.instancer.icon_params().size_px,
        };
        let pointed_at = self.hovered.as_ref();
        self.selection_view
            .point_at(pointed_at.map(|p| selection_view::entity_of(p.id)));
        let mut layer = self.hud.world_layer();
        self.selection_view.mark(
            &mut self.instancer,
            &self.selection,
            &self.snap,
            &frame,
            &mut layer,
        );
        if let Some(rect) = dragging {
            selection_view::draw_drag_rect(&mut layer, rect, scale);
        }
    }

    /// The ore the harvesters carry (WP7.2): a fill bar under each. With no harvester in the snapshot it
    /// does nothing.
    fn draw_cargo(&mut self) {
        if !self.snap.has_harvesters() {
            return;
        }
        let (width, height) = self.viewport;
        let frame = FrameGeometry {
            view_proj: self.camera.view_proj(),
            viewport: [width as f32, height as f32],
            ui_scale: self.hud.scale(),
            blend: self.instancer.blend(),
            icon_px: self.instancer.icon_params().size_px,
        };
        let mut layer = self.hud.world_layer();
        crate::cargo_view::draw(&self.instancer, &self.snap, &frame, &mut layer);
    }

    /// Another palette and other settings of the units; the models stay, those of the bridges too.
    /// When those do not load any more the water is level again, as at the start ([`crate::bridge_view::lay_water`]).
    fn restyle(&mut self, style: Style, assets: &std::path::Path) {
        apply_looks(&mut self.instancer, &self.looks, self.pack.as_ref(), style);
        add_dress(&mut self.dress, &mut self.instancer);
        // Before the kit: without it the scene is drawn anew at once, with these.
        self.dress.update(&self.snap);
        if let Err(e) = self.bridges.add_kit(&mut self.instancer, assets) {
            eprintln!("sf_game: the water is level and the bridges have no sides: {e}");
            if self.raise_water() {
                self.attach_scene();
            }
        }
        self.bridges.update(&self.snap);
    }

    /// Debug builds: `assets/config/units.ron` changed on disk. A broken
    /// file is reported and the old look stays.
    fn reload_style(&mut self, ctx: &Context, path: &std::path::Path) {
        let units = ctx.assets().path("config/units.ron");
        let same = |a: &std::path::Path, b: &std::path::Path| {
            a.canonicalize()
                .ok()
                .zip(b.canonicalize().ok())
                .is_some_and(|(a, b)| a == b)
        };
        if !same(path, &units) {
            return;
        }
        let result = std::fs::read_to_string(&units)
            .map_err(|e| e.to_string())
            .and_then(|text| Style::from_ron(&text).map_err(|e| e.to_string()))
            .map(placeholder_style);
        match result {
            Ok(style) => {
                crate::palette::remember_standard(&style);
                self.restyle(style, ctx.assets().root());
                // The player's own set of colours goes back over the new palette (WP11.5a).
                let choice = self.menu.settings().palette;
                self.apply_palette(choice, false);
                println!("reloaded {}", units.display());
            }
            Err(e) => eprintln!(
                "sf_game: keeping the old unit style, {}: {e}",
                units.display()
            ),
        }
    }
}

impl Runner {
    /// The camera pose the benchmark or the screenshot run dictates for this
    /// frame, if one of them is running.
    fn scripted_pose(&mut self, now: Instant) -> Option<(f64, (f64, f64), usize)> {
        let map = (f64::from(self.map.width()), f64::from(self.map.height()));
        if let Some(run) = &mut self.bench {
            let warmup = run.frame < bench::WARMUP_FRAMES;
            let progress = if warmup {
                0.0
            } else {
                let start = *run.flight_start.get_or_insert(now);
                match run.opts.frames {
                    Some(n) => run.rec.frames.len() as f64 / f64::from(n),
                    None => now.duration_since(start).as_secs_f64() / run.opts.seconds,
                }
            };
            let pose = bench::pose_at(progress, map);
            return Some((pose.zoom, pose.focus, pose.segment));
        }
        if let Some(shot) = &self.shots {
            let zoom = shot.steps[shot.step.min(shot.steps.len() - 1)].1;
            // `--focus x,z` (metres) decides where the shots look; the middle of the map without it.
            let focus = self.options.focus.unwrap_or((map.0 * 0.5, map.1 * 0.5));
            return Some((zoom, focus, 0));
        }
        None
    }

    /// One frame of the `--shots` run: let the camera settle, capture the
    /// frame, write it, go to the next zoom level. Returns `false` when the
    /// run is over.
    fn shots_after_render(&mut self) -> bool {
        let Some(shot) = &mut self.shots else {
            return true;
        };
        let Some(renderer) = &mut self.renderer else {
            return true;
        };
        if !shot.requested {
            // `--shots-tick`: the camera only starts to settle once the simulation is that far on.
            if self.snap.tick().0 >= self.options.shots_tick {
                shot.settled += 1;
            }
            return true;
        }
        let name = shot.steps[shot.step].0.clone();
        let Some(image) = renderer.take_capture() else {
            eprintln!("sf_game: --shots: the window could not be captured ({name})");
            self.failed.store(true, Ordering::Relaxed);
            return false;
        };
        let path = shot.dir.join(format!("{name}.png"));
        if let Err(e) = std::fs::create_dir_all(&shot.dir)
            .map_err(|e| e.to_string())
            .and_then(|()| sf_render::image::write_png(&path, &image).map_err(|e| e.to_string()))
        {
            eprintln!("sf_game: --shots: cannot write {}: {e}", path.display());
            self.failed.store(true, Ordering::Relaxed);
            return false;
        }
        println!(
            "shot: {} ({}x{}, {} units in view, {} draw calls, tick {})",
            path.display(),
            image.width,
            image.height,
            self.stats.visible,
            self.draw_calls,
            self.snap.tick()
        );
        shot.step += 1;
        shot.settled = 0;
        shot.requested = false;
        shot.step < shot.steps.len()
    }

    /// Ask for the capture once the camera has settled on the step's pose.
    fn shots_before_render(&mut self) {
        let Some(shot) = &mut self.shots else { return };
        let panels = shot.steps[shot.step.min(shot.steps.len() - 1)].2;
        if self.debug.visible() != panels {
            self.debug.set_visible(panels);
            if !panels && let Some(renderer) = &mut self.renderer {
                renderer.clear_overlay();
            }
        }
        if shot.settled >= SHOT_SETTLE_FRAMES
            && !shot.requested
            && let Some(renderer) = &mut self.renderer
        {
            renderer.capture_next_frame();
            shot.requested = true;
        }
    }

    /// Record the finished frame of the benchmark; write the report after
    /// the last one.
    fn bench_after_render(&mut self, ctx: &mut Context, started: Instant, segment: usize) {
        let Some(run) = &mut self.bench else { return };
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        run.decals_by_frame
            .insert(u64::from(run.frame), renderer.draw_stats().decal_instances);
        run.smoke_by_frame
            .insert(u64::from(run.frame), renderer.draw_stats().smoke_instances);
        run.frame += 1;
        let passes = renderer.take_gpu_pass_times();
        let gpu: Vec<(u64, f64)> = passes.iter().map(|(n, p)| (*n, p.frame_ms)).collect();
        for (n, p) in passes
            .iter()
            .filter(|(n, _)| *n > u64::from(bench::WARMUP_FRAMES))
        {
            run.passes.push((
                p.scene_ms,
                p.post_ms,
                p.shadow_ms,
                p.ao_ms,
                p.composite_ms,
                p.bloom_ms,
            ));
            run.pass_decals
                .push(run.decals_by_frame.remove(n).unwrap_or(0));
            run.pass_smoke
                .push(run.smoke_by_frame.remove(n).unwrap_or(0));
        }
        // The sim runs on its own thread: its time is not part of the frame's
        // CPU time, only reported next to it (the ticks that finished since the
        // last frame).
        let counters = self.sim.counters();
        let sim_micros = counters.step_micros;
        let sim_ms = sim_micros
            .saturating_sub(std::mem::replace(&mut self.sim_micros_seen, sim_micros))
            as f64
            / 1e3;
        let wait = renderer.last_acquire_wait().as_secs_f64() * 1e3;
        let callback_ms = started.elapsed().as_secs_f64() * 1e3;
        let allocs = renderer.alloc_stats().instance_buffers;
        let stats = renderer.draw_stats();
        if run.frame <= bench::WARMUP_FRAMES {
            run.allocs_seen = allocs;
            run.sim_base = counters;
            return;
        }
        // The interval to the previous frame's start (the first measured
        // frame follows the last warm-up frame).
        let frame_ms = self.frame_ms.0.last().copied().unwrap_or(callback_ms);
        let last = |s: &Samples| s.0.last().copied().unwrap_or(0.0);
        run.rec.push(FrameSample {
            frame_ms,
            cpu_ms: (callback_ms - wait).max(0.0),
            build_ms: last(&self.build_ms),
            upload_ms: last(&self.upload_ms),
            render_ms: (last(&self.render_ms) - wait).max(0.0),
            sim_ms,
            units_in_view: self.stats.visible,
            draw_calls: stats.total_draw_calls(),
            triangles: stats.terrain_triangles + stats.dynamic_triangles,
            buffer_allocs: (allocs - run.allocs_seen) as u32,
            effect_instances: stats.effect_instances,
            segment: segment as u8,
        });
        run.allocs_seen = allocs;
        run.rec.push_gpu(gpu, bench::WARMUP_FRAMES);
        let finished = match run.opts.frames {
            Some(n) => run.rec.frames.len() >= n as usize,
            None => run
                .flight_start
                .is_some_and(|s| s.elapsed().as_secs_f64() >= run.opts.seconds),
        };
        if finished && !run.done {
            run.done = true;
            self.finish_bench(ctx);
        }
    }

    /// Write `bench.json` and leave.
    fn finish_bench(&mut self, ctx: &mut Context) {
        // The checksum after every 100th tick: `history[k]` is the world after
        // the (k + 1)-th tick, so the list reads "after N ticks".
        if let Some(run) = &mut self.bench {
            run.rec.checksums = self.sim.checkpoints();
        }
        let Some(run) = &self.bench else { return };
        let Some(renderer) = &self.renderer else {
            return;
        };
        let screen = ctx.screen_report();
        let size = ctx.size();
        let requested = match self.options.screen {
            sf_engine::ScreenMode::Windowed => "windowed".to_owned(),
            sf_engine::ScreenMode::Borderless => "borderless fullscreen".to_owned(),
            sf_engine::ScreenMode::Fixed { width, height } => {
                format!("{width}x{height} fullscreen")
            }
        };
        let adapter = renderer.adapter_summary();
        let software = adapter.contains("Cpu") || adapter.to_lowercase().contains("warp");
        let present = renderer.present_info();
        let facts = bench::RunFacts {
            host: bench::Host {
                os: std::env::consts::OS,
                arch: std::env::consts::ARCH,
                adapter,
                backend_env: std::env::var("WGPU_BACKEND").ok(),
            },
            display: bench::Display {
                requested,
                actual: renderer.size(),
                screen_mode: screen.mode.to_owned(),
                monitor: screen.monitor.clone(),
                monitor_size: screen.monitor_size,
                refresh_hz: (screen.refresh_mhz > 0)
                    .then(|| f64::from(screen.refresh_mhz) / 1000.0),
                note: screen.note.clone().or_else(|| {
                    let fullscreen = screen.mode != "windowed";
                    let wanted = match self.options.screen {
                        sf_engine::ScreenMode::Fixed { width, height } => Some((width, height)),
                        _ => screen.monitor_size,
                    };
                    (fullscreen && Some(renderer.size()) != wanted).then(|| {
                        format!(
                            "fullscreen was requested but the frames are {}x{} (the window \
                             system did not grant it)",
                            size.width, size.height
                        )
                    })
                }),
            },
            present: bench::Present {
                mode: present.mode.clone(),
                vsync: present.mode == "Fifo",
                requested: match self.options.present {
                    sf_render::Present::Vsync => "vsync",
                    sf_render::Present::Uncapped => "uncapped",
                },
                note: present.note.clone(),
            },
            scene: bench::Scene {
                units: self.units,
                buildings: self.buildings,
                models: self.options.models.clone(),
                map_cells: self.cells,
                map_metres: (self.map.width(), self.map.height()),
                metres_per_cell: sf_math::CELL_METRES,
                instance_buffers_reserved: self.options.reserve,
                combat: self.options.fight,
                skirmish_units: self.skirmish_units,
            },
            flight: bench::FlightInfo {
                progress_by: if run.opts.frames.is_some() {
                    "frames"
                } else {
                    "time"
                },
                seconds: run.opts.seconds,
                frames_limit: run.opts.frames,
                warmup_frames: bench::WARMUP_FRAMES,
                segments: bench::SEGMENTS.iter().map(|s| s.name.to_owned()).collect(),
            },
            gpu_note: run.gpu_note.clone(),
            gpu_enabled: run.gpu_enabled,
            software_adapter: software,
            ticks: self.snap.tick().0,
            sim: {
                let now = self.sim.counters();
                let base = run.sim_base;
                bench::SimRun {
                    tick_ms: self.sim.tick_ms_since(base.ticks as usize),
                    behind_passes: now.behind_passes - base.behind_passes,
                    clock_resets: now.clock_resets - base.clock_resets,
                    late_commands: now.late_commands - base.late_commands,
                    late_publishes: now.late_publishes - base.late_publishes,
                    extra_tick_ms: self.options.sim_delay.as_secs_f64() * 1e3,
                }
            },
            effects: {
                let (now, base) = (self.sim.counters(), run.sim_base);
                let (fx, pool) = (self.fx.counters(), self.fx.pool_stats());
                bench::EffectsInfo {
                    fx_events: now.fx_recorded - base.fx_recorded,
                    fx_dropped: now.fx_dropped - base.fx_dropped,
                    particles_peak: pool.peak,
                    particles_dropped: pool.dropped,
                    smoke_refused: pool.smoke_refused,
                    tracer_dots_dropped: fx.tracer_dots_dropped,
                    flashes_at_anchor: fx.flashes_at_anchor,
                    flashes_by_rule: fx.flashes_by_rule,
                    effect_instances: bench::Counts::default(),
                }
            },
        };
        let report = Report::build(&run.rec, facts);
        match std::fs::write(&run.opts.out, report.to_json()) {
            Ok(()) => println!("bench: wrote {}", run.opts.out.display()),
            Err(e) => {
                eprintln!("sf_game: cannot write {}: {e}", run.opts.out.display());
                self.failed.store(true, Ordering::Relaxed);
            }
        }
        if let Some(s) = &report.frame_ms {
            println!(
                "bench: {} frames, frame ms p50 {:.2} p95 {:.2} p99 {:.2} max {:.2}; \
                 cpu p99 {}; gpu {}; sim tick ms {}; hitches > {} ms: {}",
                s.samples,
                s.p50,
                s.p95,
                s.p99,
                s.max,
                report
                    .cpu_ms
                    .as_ref()
                    .map_or("n/a".to_owned(), |c| format!("{:.2}", c.p99)),
                report
                    .gpu_ms
                    .stats
                    .as_ref()
                    .map_or("n/a".to_owned(), |g| format!("p99 {:.2}", g.p99)),
                report.sim.tick_ms.as_ref().map_or("n/a".to_owned(), |t| {
                    format!("p50 {:.2} p99 {:.2} max {:.2}", t.p50, t.p99, t.max)
                }),
                bench::HITCH_MS,
                report.hitches.count,
            );
        }
        if let Some(run) = &self.bench
            && !run.passes.is_empty()
        {
            let stat = |pick: fn(&PassRow) -> f64| {
                let mut v: Vec<f64> = run.passes.iter().map(pick).collect();
                v.sort_by(f64::total_cmp);
                let mean = v.iter().sum::<f64>() / v.len() as f64;
                (mean, v[((v.len() - 1) as f64 * 0.99) as usize])
            };
            let (scene, post, shadow, ao, composite, bloom) = (
                stat(|p| p.0),
                stat(|p| p.1),
                stat(|p| p.2),
                stat(|p| p.3),
                stat(|p| p.4),
                stat(|p| p.5),
            );
            println!(
                "bench: GPU passes over {} frames: sun shadow mean {:.3} p99 {:.3} ms, scene mean {:.3} p99 {:.3} ms, grade mean {:.3} p99 {:.3} ms, ao mean {:.3} p99 {:.3} ms (of which the composite pass mean {:.3} p99 {:.3} ms), bloom mean {:.3} p99 {:.3} ms (grade preset {}, sun shadows {}, msaa {}, surface {}, ao {}, haze {}, bloom {})",
                run.passes.len(),
                shadow.0,
                shadow.1,
                scene.0,
                scene.1,
                post.0,
                post.1,
                ao.0,
                ao.1,
                composite.0,
                composite.1,
                bloom.0,
                bloom.1,
                self.grade.name(),
                if self.sun_shadows { "on" } else { "off" },
                self.msaa,
                if self.options.surface { "on" } else { "off" },
                if self.options.ao { "on" } else { "off" },
                if self.options.haze { "on" } else { "off" },
                if self.options.bloom { "on" } else { "off" }
            );
        }
        if let Some(run) = &self.bench
            && run.pass_decals.len() == run.passes.len()
            && run.pass_decals.iter().any(|d| *d > 0)
        {
            let mean = |with: bool| {
                let v: Vec<f64> = run
                    .passes
                    .iter()
                    .zip(&run.pass_decals)
                    .filter(|(_, d)| (**d > 0) == with)
                    .map(|(p, _)| p.0)
                    .collect();
                (v.len(), v.iter().sum::<f64>() / v.len().max(1) as f64)
            };
            let drawn: Vec<u32> = run.pass_decals.iter().copied().filter(|d| *d > 0).collect();
            let (with, without) = (mean(true), mean(false));
            println!(
                "bench: decals: {} of {} frames drew decals (up to {}, mean {:.0} instances); scene pass mean {:.3} ms with them, {:.3} ms without ({} frames)",
                with.0,
                run.passes.len(),
                drawn.iter().max().copied().unwrap_or(0),
                drawn.iter().map(|d| f64::from(*d)).sum::<f64>() / drawn.len().max(1) as f64,
                with.1,
                without.1,
                without.0
            );
        }
        if let Some(run) = &self.bench
            && run.pass_smoke.len() == run.passes.len()
        {
            let mean = |with: bool| {
                let v: Vec<f64> = run
                    .passes
                    .iter()
                    .zip(&run.pass_smoke)
                    .filter(|(_, d)| (**d > 0) == with)
                    .map(|(p, _)| p.0)
                    .collect();
                (v.len(), v.iter().sum::<f64>() / v.len().max(1) as f64)
            };
            let drawn: Vec<u32> = run.pass_smoke.iter().copied().filter(|d| *d > 0).collect();
            let (with, without) = (mean(true), mean(false));
            println!(
                "bench: smoke ({}): {} of {} frames drew puffs (up to {}, mean {:.0}); scene pass mean {:.3} ms with them, {:.3} ms without ({} frames)",
                if self.smoke.is_some() {
                    "soft"
                } else {
                    "off: flat discs"
                },
                with.0,
                run.passes.len(),
                drawn.iter().max().copied().unwrap_or(0),
                drawn.iter().map(|d| f64::from(*d)).sum::<f64>() / drawn.len().max(1) as f64,
                with.1,
                without.1,
                without.0
            );
        }
        for caveat in &report.criterion.caveats {
            println!("bench: note: {caveat}");
        }
        ctx.request_exit();
    }
}

impl App for Runner {
    fn on_start(&mut self, ctx: &mut Context) {
        self.open(ctx, None);
    }

    /// Nothing: the simulation steps on its own thread, with its own 20 Hz
    /// clock (WP1.15), and `render` takes whatever it has published.
    fn fixed_update(&mut self, _ctx: &mut Context, _tick: u64) {}

    fn render(&mut self, ctx: &mut Context, _engine_alpha: f32) {
        self.frames += 1;
        let now = Instant::now();
        let first_frame = *self.first_frame.get_or_insert(now);
        self.open_asked_briefing();
        if self.briefing.playing.is_some() {
            self.last_frame = Some(now);
            let over_time = self
                .exit_after
                .is_some_and(|limit| self.started.is_some_and(|s| now.duration_since(s) >= limit));
            if !self.briefing_frame(ctx, now) || over_time {
                ctx.request_exit();
            }
            return;
        }
        // The hitch log: one comparison for a frame that was not slow (`docs/rules/hitch_log.md`).
        let sim = &self.sim;
        self.hitch.begin_frame(now, |from| {
            sim.slow_ticks(from, sim.latest().tick().0.max(from))
        });
        // The sim thread's newest snapshot is this frame's world. How far
        // between its last two states the picture is comes from the sim's own
        // clock, not from the engine's accumulator.
        self.pull_snapshot(now);
        self.poll_replay();
        self.poll_jump();
        // The saves of the frame: `--save-at`, quick saves, autosaves and the last match.
        self.poll_saving();
        self.hitch.set_tick(self.snap.tick().0);
        self.hitch.lap(Lap::Snapshot, Instant::now());
        let alpha = interpolation_alpha(now, self.snap.pace());
        if !self.sim.is_running() {
            // `stop` joins the finished thread and prints its panic message,
            // if it had one.
            let exit = self.sim.stop();
            eprintln!(
                "sf_game: the simulation thread stopped{}; leaving",
                if exit.panicked { " (it panicked)" } else { "" }
            );
            self.failed.store(true, Ordering::Relaxed);
            ctx.request_exit();
        }
        let frame_dt = self.last_frame.replace(now).map(|t| now.duration_since(t));
        if let Some(d) = frame_dt {
            self.frame_ms.push(d);
        }
        let dt = frame_dt.map_or(0.0, |d| d.as_secs_f64()).min(MAX_CAMERA_DT);
        // The menus (WP11.5a): what the window is doing, and a menu that `--menu` asked for.
        self.menu.set_live(Live {
            fullscreen: ctx.is_fullscreen(),
            ra: self.ra_load(),
        });
        self.open_pending_menu(ctx);
        // The end of a mission of the campaign (WP12.8-6): its win is written, its result opens.
        self.poll_mission_end();
        let menu_was_open = self.menu.is_open();
        self.update_debug_ui(ctx);
        self.shots_before_render();
        // Build the UI first (it may move the camera on a minimap click), then
        // let the camera read the input the UI left over.
        let mut stats = self.frame_stats(now, ctx.scale_factor());
        stats.commands = self.command_bar(ctx.bindings());
        stats.objectives = stats.objectives.map(|o| o.with_key(ctx.bindings()));
        // The build pictures of the local faction (WP11.17h), their team area in the player's colour as
        // the world's light mutes it. Loaded into the atlas once per faction.
        if self.start.ready() {
            self.load_build_pictures();
        }
        self.show_progress();
        // No HUD behind the start menu (WP11.17d): what lies there is not a game of the player's.
        self.hud.set_hidden(self.hud_hidden());
        let menu = menu_was_open.then_some(&self.menu);
        self.hud
            .frame(ctx, &mut self.camera, &self.snap, &self.ghosts, stats, menu);
        // Clicks on the menu, Esc and the key a rebinding waits for (WP11.5a). A choice may swap the
        // scene (a restart): from here on the frame is the new one's.
        let was_capturing = self.menu.capturing().is_some();
        self.handle_menu(ctx);
        // The quick keys (WP13.3a): F5 and F9 by default; with a menu open they only say so.
        self.quick_keys_from(
            ctx.actions(),
            was_capturing,
            menu_was_open || self.menu.is_open(),
        );
        // Whatever the menu did, nothing below is for the game while it was open or is now.
        let menu_open = menu_was_open || self.menu.is_open();
        let scripted = self.scripted_pose(now);
        if self.pose_stage(now) {
            // The backdrop's camera (WP11.17d), in pictures too.
        } else if let Some((zoom, focus, _)) = scripted {
            // The benchmark and the screenshots fly their own path; input is
            // ignored. Zoom first: setting the focus puts the pivot on the
            // ground at the zoom's clearance.
            self.camera.set_zoom(zoom);
            self.camera.set_focus(DVec2::new(focus.0, focus.1));
        } else {
            // A menu takes the keys, the wheel and the screen edges too: the camera stands still.
            let input = if menu_open {
                CameraInput::default()
            } else {
                self.camera_input(ctx, dt)
            };
            self.camera.update(dt, &input);
        }
        self.hitch.lap(Lap::Ui, Instant::now());
        let ready = self.start.ready();
        if ready && self.renderer.is_some() {
            let view_proj = self.camera.view_proj();
            if let Some(renderer) = &mut self.renderer {
                renderer.set_view_proj(view_proj);
                // The haze is measured in focus distances: the eye to the point the camera looks at.
                renderer.set_focus_distance(Some(self.camera.distance() as f32));
            }
            // The cursor, unless the UI, an F1 panel or a menu has it.
            let blocked = self.hud.pointer_over_ui() || self.debug.pointer_over_panel();
            let cursor = self.hover_at.or_else(|| {
                ctx.input()
                    .cursor()
                    .filter(|_| !blocked)
                    .map(|(x, y)| (x as f32, y as f32))
            });
            let cursor = cursor.filter(|_| !menu_open);
            let clock = self.anims.clock_at(self.snap.tick().0, alpha);
            self.apply_gear();
            self.apply_recoils(clock);
            self.build_units(alpha, clock, cursor);
            self.build_effects(alpha, dt as f32);
            self.build_decals(alpha, clock);
            self.wear_ground();
            self.clear_tufts_under_structures();
            // The shots this frame showed start their shooters' `fire` clips (WP11.7e-2) and their recoil.
            self.anims.on_fire(self.fx.shown(), clock);
            self.note_recoils(clock);
            // The backdrop has no bars, marks or ghost: they are the player's, not the picture's.
            if !self.stage.shown {
                self.mark_selection();
                self.draw_cargo();
                self.draw_ghost();
                self.draw_construction_bars();
                self.draw_storage_bars();
                self.draw_repair_marks();
                self.draw_fog_debug();
                self.draw_production();
            }
            // Under a menu the game cursor is gone and the system's is back.
            let game_cursor =
                game_cursor_at(self.shots.is_some(), self.hover_at, cursor).filter(|_| !menu_open);
            self.update_cursor(ctx, game_cursor);
            let started = Instant::now();
            self.hitch.lap(Lap::Scene, started);
            let mut buffers = None;
            if let Some(renderer) = &mut self.renderer {
                renderer.upload_units(&self.instancer);
                let a = renderer.alloc_stats();
                buffers = Some((a.instance_buffers, a.instance_bytes));
            }
            let uploaded = Instant::now();
            let upload = uploaded.duration_since(started);
            self.upload_ms.push(upload);
            self.hitch.lap(Lap::Upload, uploaded);
            if let Some((total, bytes)) = buffers {
                self.hitch
                    .observe_buffers(total, bytes, upload.as_secs_f64() * 1e3);
            }
        }
        let mut sounds_started = 0u32;
        let announce_ms = self.now_ms();
        let announcer_quiet = self.announcer_quiet();
        // The listener follows the camera (it does not rotate, so right = +X).
        // The camera works in metres, so does the audio.
        let focus = self.camera.focus();
        let focus_y = self.camera.focus_height() as f32;
        // The status announcements of the base (WP11.2c), from the same snapshot and the same shown
        // events; only in a match, where the local player has a base. What is raised also stands at the
        // top left of the HUD for a while ([`crate::alerts`]), without sound too.
        // Not above 2x or while a jump runs (WP13.2b): the lines would queue up or come late.
        // Nor on the menu's backdrop, whatever scene the session's options still name.
        let in_match = self.options.scene == Scene::Match && !self.stage.shown;
        if announcer_runs(in_match, announcer_quiet) {
            let tick = self.snap.tick().0;
            observe_base(
                &mut self.announcer,
                &self.snap,
                self.catalog.as_ref(),
                announce_ms,
            );
            for a in announce::deaths(self.fx.shown(), commands::LOCAL_PLAYER) {
                self.announcer.raise_live(a, announce_ms);
            }
            let look = crate::hud_layout::shipped_look();
            let raised = self.announcer.take_raised();
            self.alerts
                .take(&raised, announce_ms, look.alert_ms, &look.words.alerts);
            let said = match &mut self.audio {
                Some(audio) => self.announcer.speak(announce_ms, audio),
                None => {
                    self.announcer.speak(announce_ms, &mut announce::Mute);
                    None
                }
            };
            if let Some(said) = said {
                println!("announce: tick {tick} {}", said.event());
            }
        }
        if let Some(audio) = &mut self.audio {
            audio.set_listener(Listener::new(
                [focus.x as f32, focus_y, focus.y as f32],
                [1.0, 0.0, 0.0],
                self.camera.distance() as f32,
            ));
            audio.update();
            // The music follows the fight the camera looks at (calm or combat), from the same shown events.
            let now = self.snap.tick().0;
            let mood =
                self.fx_sound
                    .music_frame(&self.fx, [focus.x as f32, focus.y as f32], now, audio);
            for t in audio.take_music_trace() {
                println!("music: tick {now} mood {} track {}", t.mood.name(), t.track);
                self.hitch.note(|| {
                    format!(
                        "music: tick {now} mood {} track {} starts",
                        t.mood.name(),
                        t.track
                    )
                });
            }
            if let Some(l) = audio.last_music_load()
                && self.music_load_logged != Some(l)
            {
                self.music_load_logged = Some(l);
                self.hitch.note(|| {
                    format!(
                        "music: a track was decoded on the background thread in {:.0} ms ({} frames)",
                        l.decode.as_secs_f64() * 1000.0,
                        l.frames
                    )
                });
                println!(
                    "music: track decoded on a background thread in {:.0} ms, {} frames ({:.1} MiB in memory); mood now {}",
                    l.decode.as_secs_f64() * 1000.0,
                    l.frames,
                    l.frames as f64 * 8.0 / 1048576.0,
                    mood.name()
                );
            }
            // The shots, hits and deaths the picture showed this frame, heard from where the camera is.
            sounds_started = self.fx_sound.play_frame(&mut self.fx, audio).planned;
        }
        self.hitch.lap(Lap::Audio, Instant::now());
        let water_time = self.water_time(alpha);
        if let Some(renderer) = &mut self.renderer {
            // The GPU time of this frame arrives frames later; the number
            // lets the benchmark credit it to this frame (`bench_after_render`
            // counts `run.frame` up after the draw).
            renderer.set_gpu_frame_tag(self.bench.as_ref().map_or(0, |b| u64::from(b.frame)));
            // The grain moves at the rate of the grade file, held for a film frame (WP11.11a).
            // Under `--shots` and `--bench` it follows the drawn tick instead of the wall clock, so
            // their pictures are reproducible.
            let fixed = (self.shots.is_some() || self.bench.is_some()).then(|| self.snap.tick().0);
            renderer.set_grade_seed(self.grade.frame_seed(now, fixed));
            // The wind of the cutout foliage (WP11.11g): the game clock, weaker the farther the
            // camera (foliage_look.ron, `zoom`). Calm for a scene without foliage: nothing reads it.
            let wind = foliage_wind(
                renderer.foliage_look(),
                &self.anims,
                self.snap.tick().0,
                alpha,
                self.camera.zoom() as f32,
            );
            renderer.set_wind(wind);
            renderer.set_water_time(water_time);
            // The F1 panel shows the GPU time of the passes; the benchmark takes the same list
            // itself, so it is left to it.
            // `--gpu-times` (WP11.14g) keeps them all for the exit summary, without the panel in the picture.
            if (self.debug.visible() || self.options.gpu_times) && self.bench.is_none() {
                renderer.enable_gpu_timing();
                for (_, times) in renderer.take_gpu_pass_times() {
                    if self.options.gpu_times {
                        self.gpu_ms.0.push(times.frame_ms);
                        self.gpu_shadow_ms.0.push(times.shadow_ms);
                        self.gpu_scene_ms.0.push(times.scene_ms);
                    }
                    self.gpu_passes = Some(times);
                }
            }
            // Debug gizmo lines (WP1.18, `docs/rules/debug_gizmos.md`): cleared and refilled every
            // frame a toggle is on, handed to the renderer last so the HUD draws over them; an empty
            // list is sent once when the last toggle turns off, so the picture goes back to the one
            // from before this package, bit for bit.
            let gizmo_toggles = self.debug.state.gizmos;
            let gizmos_active = crate::debug_gizmos::active(
                &gizmo_toggles,
                self.shots.is_some(),
                self.bench.is_some(),
            );
            let depth_pull = self.reload_looks.gizmos.gizmos.depth_pull;
            if gizmos_active {
                self.gizmos.clear();
                crate::debug_gizmos::fill(
                    &mut self.gizmos,
                    &gizmo_toggles,
                    &self.reload_looks.gizmos,
                    &self.snap,
                    alpha,
                    &self.map,
                    self.camera.view_proj(),
                    renderer.ground_range(),
                    self.instancer.shadow_instances(),
                    renderer.sun_light_frame(),
                    &renderer.terrain_chunk_boxes(),
                );
                renderer.set_gizmos(&self.gizmos.lines, depth_pull);
                self.gizmos_were_active = true;
            } else if self.gizmos_were_active {
                renderer.set_gizmos(&[], depth_pull);
                self.gizmos_were_active = false;
            }
            let drawing = Instant::now();
            let drawn = if ready {
                self.hud.draw(renderer)
            } else {
                self.hud
                    .draw_over_fill(renderer, MenuLook::embedded().fill())
            };
            let drew = Instant::now();
            self.render_ms.push(drew.duration_since(drawing));
            let (submit, present) = renderer.last_submit_and_present();
            self.hitch
                .lap_draw(drew, renderer.last_acquire_wait(), submit, present);
            self.hitch.observe_acquire(
                renderer.last_acquire_outcome(),
                renderer.last_acquire_wait(),
            );
            if let Err(e) = drawn {
                eprintln!("sf_game: render failed: {e}");
                self.failed.store(true, Ordering::Relaxed);
                ctx.request_exit();
            }
            // Level selection and culling happen inside render().
            self.terrain = renderer.terrain_stats();
            self.draw_calls = renderer.draw_stats().total_draw_calls();
        }
        self.start.tell_frame(menu_open);
        self.go_on_starting(ctx.assets().root());
        // Decided once, before the handlers: the click that puts the structure
        // away must not also order the selection (handle_build ends build mode).
        let right_click = RightClick::for_frame(self.build.is_active(), self.mode_is_on());
        if menu_open {
            // No click, key or drag reaches the sidebar, the map or the orders while a menu is open
            // (WP11.5a); a drag the player had begun is dropped, not finished by the next click.
            self.pointer.cancel();
        } else {
            let keys = Keys::of(ctx);
            self.handle_replay_keys(&keys);
            self.hud.objectives_key(ctx.actions());
            self.handle_play_before_selection(&keys, now);
            self.handle_selection(ctx);
            self.handle_play_after_selection(&keys, right_click);
        }
        let actions = ctx.actions();
        if actions.pressed(Action::ToggleFullscreen) && fullscreen_key_works(menu_open) {
            ctx.toggle_fullscreen();
            println!("fullscreen: {}", ctx.is_fullscreen());
        }
        // A sound where the cursor points on the terrain (the focus if it is
        // off the window or the sky), so pan and zoom can be heard: on the
        // test-sound key and on a click that the UI did not take.
        let clicked = ctx.input().button_pressed(MouseButton::Left)
            && !self.hud.pointer_over_ui()
            && !self.debug.pointer_over_panel()
            && !menu_open;
        if (actions.pressed(Action::PlayTestSound) || clicked)
            && let Some(audio) = &mut self.audio
        {
            let at = ctx
                .input()
                .cursor()
                .and_then(|(x, y)| self.camera.ground_point_3d(DVec2::new(x, y)))
                .unwrap_or(sf_render::camera::DVec3::new(
                    focus.x,
                    focus_y.into(),
                    focus.y,
                ));
            audio.play_at("test_click", [at.x as f32, at.y as f32, at.z as f32]);
        }
        // Esc ends the program where there are no menus (the crowd, the benchmark); with menus it
        // is the menu key, handled in `handle_menu`.
        if actions.pressed(Action::Quit) && !self.menus {
            println!("quit requested");
            ctx.request_exit();
        }

        if let Some((_, _, segment)) = scripted
            && self.bench.is_some()
        {
            self.bench_after_render(ctx, now, segment);
        }
        if !self.shots_after_render() {
            ctx.request_exit();
        }
        if let Some(limit) = self.exit_after
            && self
                .started
                .map(|s| {
                    if self.options.gpu_times {
                        first_frame
                    } else {
                        s
                    }
                })
                .is_some_and(|s| now.duration_since(s) >= limit)
        {
            println!("--exit-after reached");
            ctx.request_exit();
        }
        if now >= self.report_at {
            let ft = ctx.frame_stats().summary();
            match ft {
                Some(f) => println!(
                    "{} fps, {} ticks/s (total {}), frame ms avg {:.2} p99 {:.2} max {:.2}, \
                     units {}/{} visible ({} models, levels {:?}, {} icons), \
                     terrain {}/{} chunks {} tris, {} draw calls",
                    self.frames,
                    self.ticks,
                    self.snap.tick().0,
                    f.avg.as_secs_f64() * 1e3,
                    f.p99.as_secs_f64() * 1e3,
                    f.max.as_secs_f64() * 1e3,
                    self.stats.visible,
                    self.stats.total,
                    self.stats.models,
                    self.stats.per_lod,
                    self.stats.icons,
                    self.terrain.chunks_visible,
                    self.terrain.chunks_total,
                    self.terrain.triangles,
                    self.draw_calls,
                ),
                None => println!("{} fps, {} ticks/s", self.frames, self.ticks),
            }
            self.ticks_shown = self.ticks;
            self.frames = 0;
            self.ticks = 0;
            self.report_at += Duration::from_secs(1);
        }
        let end = Instant::now();
        self.hitch.lap(Lap::Input, end);
        self.hitch.end_frame(end, sounds_started);
    }

    fn on_window_event(&mut self, ctx: &mut Context, event: &winit::event::WindowEvent) -> bool {
        // The hitch log keeps the events that move or hide the window: they belong on the line of the
        // frame they fell in (cursor moves and keys do not).
        if let Some(text) = crate::hitch::window_note(event) {
            self.hitch.note(|| text);
        }
        // egui sees events first while the panels are open; hidden = free.
        self.debug.on_event(ctx.window(), event)
    }

    fn on_resize(&mut self, _ctx: &mut Context, size: Resized) {
        // Runs in the event handler, so its time lands in the gap of the frame; the hitch log names it
        // (surface configure waits for the GPU, the depth texture is made again).
        let started = Instant::now();
        self.viewport = (size.width, size.height);
        self.camera.set_viewport(size.width, size.height);
        if let Some(renderer) = &mut self.renderer {
            renderer.resize(size.width, size.height);
        }
        let took = started.elapsed();
        self.hitch.note(|| {
            format!(
                "on_resize {}x{}: surface configure and depth texture took {:.1} ms",
                size.width,
                size.height,
                took.as_secs_f64() * 1e3
            )
        });
        println!(
            "resized {}x{} @ {}",
            size.width, size.height, size.scale_factor
        );
    }

    fn on_asset_changed(&mut self, ctx: &mut Context, path: &std::path::Path) {
        if let Some(audio) = &mut self.audio {
            audio.on_asset_changed(path);
        }
        match crate::look_reload::route_for(ctx.assets().root(), path) {
            Some(crate::look_reload::Route::Reload(crate::look_reload::Target::Units)) => {
                self.reload_style(ctx, path);
            }
            Some(crate::look_reload::Route::Reload(crate::look_reload::Target::Ui)) => {
                self.hud.reload_config(ctx.assets().root());
            }
            Some(crate::look_reload::Route::Reload(crate::look_reload::Target::Input)) => {
                // The engine has read input.ron again; the player's own keys go back over it (WP11.5a).
                self.reload_shipped_keys(ctx);
            }
            Some(crate::look_reload::Route::Reload(target)) => {
                self.pending_looks.push((*target, path.to_path_buf()));
            }
            Some(crate::look_reload::Route::Restart(reason)) => {
                println!("restart needed: {} ({reason})", path.display());
            }
            None => {}
        }
        println!("asset changed: {}", path.display());
    }

    fn on_exit(&mut self, ctx: &mut Context) {
        self.warn_pending_save("the game ended before that tick");
        // The writer thread finishes what it was given and is joined (WP13.3b-3).
        self.finish_writes();
        if self.os_cursor_hidden {
            ctx.window().set_cursor_visible(true);
            self.os_cursor_hidden = false;
        }
        if let Some(renderer) = &self.renderer {
            let a = renderer.alloc_stats();
            let grew = self.hitch.growth();
            let slowest = grew.iter().map(|g| g.upload_ms).fold(0.0, f64::max);
            println!(
                "summary: instance buffers {} ({} bytes) at exit; {} frames grew them, their upload lap max {:.2} ms",
                a.instance_buffers,
                a.instance_bytes,
                grew.len(),
                slowest
            );
        }
        self.renderer = None; // release the surface before the window goes
        // Stop the sim thread first: the summary reads its final numbers.
        let exit = self.sim.stop().clone();
        let tick_ms = Samples(self.sim.tick_ms_since(0));
        println!("exit after {} ticks", exit.ticks);
        // The hitch log (WP1.16a): the totals first, then the file `--hitch-log` asked for.
        let sim_totals = self.sim_totals(&exit, &tick_ms);
        println!("summary: {}", self.hitch.summary(&sim_totals));
        if let Some(path) = &self.options.hitch_log {
            match self.hitch.write(path, &sim_totals) {
                Ok(()) => println!(
                    "hitch log: wrote {} ({} frames over {} ms described)",
                    path.display(),
                    self.hitch.lines().len(),
                    crate::hitch::LOG_MS
                ),
                Err(e) => eprintln!("sf_game: hitch log: {e}"),
            }
        }
        self.write_record(&exit, None);
        {
            let c = self.fx.counters();
            println!(
                "summary: dust {} puffs made, {} refused (pool share), {} sources over the cap",
                c.dust_puffs, c.dust_refused, c.dust_sources_capped
            );
            println!(
                "summary: effect sprites {} (at most {} in a frame), {} went for the budget",
                if self.fx.has_sprites() { "on" } else { "off" },
                c.sprites_peak,
                c.sprites_dropped
            );
        }
        println!("summary: fight sounds {:?}", self.fx_sound.totals());
        println!("summary: announcements {:?}", self.announcer.stats());
        // Summary for the stress test (software rendering: no fps claim).
        println!(
            "summary: {} units requested, {} in the world, {} frames",
            self.units,
            self.snap.len(),
            self.frame_ms.0.len() + 1,
        );
        println!(
            "summary: frame ms {} (first {WARMUP_FRAMES} skipped)",
            self.frame_ms.describe(WARMUP_FRAMES)
        );
        if self.options.gpu_times {
            for (what, samples) in [
                ("frame", &self.gpu_ms),
                ("shadow", &self.gpu_shadow_ms),
                ("scene", &self.gpu_scene_ms),
            ] {
                println!(
                    "summary: GPU {what} ms {} (first {WARMUP_FRAMES} skipped)",
                    samples.describe(WARMUP_FRAMES)
                );
            }
        }
        println!(
            "summary: build+cull+LOD+icons ms {}",
            self.build_ms.describe(WARMUP_FRAMES)
        );
        println!(
            "summary: pick+terrain ray ms {}",
            self.pick_ms.describe(WARMUP_FRAMES)
        );
        println!(
            "summary: instance upload ms {}",
            self.upload_ms.describe(WARMUP_FRAMES)
        );
        println!(
            "summary: per-snapshot convert+bucket ms (main thread) {}",
            self.tick_ms.describe(WARMUP_FRAMES / 3)
        );
        println!(
            "summary: minimap fog uploads ms (inside the snapshot lap) {}",
            self.fog_ms.describe(0)
        );
        println!(
            "summary: sim thread tick ms {}",
            tick_ms.describe(WARMUP_FRAMES / 3)
        );
        let counters = self.sim.counters();
        let moved = self.sim.moved_commands();
        println!(
            "summary: {} commands were moved to a later tick (asked for, ran at): {:?}",
            moved.len(),
            moved
                .iter()
                .map(|m| (m.requested.0, m.effective.0))
                .collect::<Vec<_>>()
        );
        println!(
            "summary: sim thread behind {} passes, clock restarts {}, late commands {}, \
             late snapshots {}",
            counters.behind_passes,
            counters.clock_resets,
            counters.late_commands,
            counters.late_publishes
        );
        println!(
            "summary: last frame {} of {} instances visible ({} of {} tiles), \
             per mesh {:?}, {} draw calls",
            self.stats.visible,
            self.stats.total,
            self.stats.tiles_visible,
            self.stats.tiles_total,
            self.stats.per_mesh,
            self.draw_calls,
        );
        println!(
            "summary: last frame terrain {}/{} chunks, {} triangles, {} terrain draw calls, \
             chunks per level {:?}",
            self.terrain.chunks_visible,
            self.terrain.chunks_total,
            self.terrain.triangles,
            self.terrain.draw_calls,
            self.terrain.per_level,
        );
        println!(
            "summary: last frame {} models (levels {:?}, {} triangles, {} draw calls), \
             {} icons ({} draw call), icon alpha {:.2}, model scale {:.2}, hovered {}",
            self.stats.models,
            self.stats.per_lod,
            self.stats.model_triangles,
            self.stats.model_draw_calls,
            self.stats.icons,
            self.stats.icon_draw_calls,
            self.unit_view.icon_alpha,
            self.unit_view.model_scale,
            self.unit_view
                .hovered
                .as_ref()
                .map_or_else(|| "none".to_string(), |h| format!("{} via {}", h.id, h.via)),
        );
    }
}

/// The set-up of the renderer in steps (WP11.11v, [`ground_start`]).
impl Runner {
    /// The window is there: the sound, the keys and the renderer, from `opened` if the window came before the scene
    /// ([`boot`]) and otherwise now.
    fn open(&mut self, ctx: &mut Context, opened: Option<boot::Opened>) {
        let now = Instant::now();
        if opened.is_none() {
            sf_render::trace_start("the window is open");
        }
        self.started = Some(opened.as_ref().map_or(now, |o| o.at));
        self.report_at = now + Duration::from_secs(1);
        let s = ctx.size();
        let screen = ctx.screen_report();
        println!(
            "window {}x{} px ({}{}), scale factor {}, assets {}",
            s.width,
            s.height,
            screen.mode,
            screen
                .note
                .as_ref()
                .map_or(String::new(), |n| format!(", {n}")),
            ctx.scale_factor(),
            ctx.assets().root().display()
        );
        // The player's own keys go over the ones of `input.ron` (WP11.5a). The window mode,
        // the frame cap and the present mode were decided before the window was made
        // (`settings::startup`).
        self.reload_shipped_keys(ctx);
        self.apply_look_settings();
        let behind = ground_start::behind_the_menu(&self.options, self.menu.is_open());
        let (renderer, ui) = match opened {
            Some(o) => {
                self.start.sound = Some(o.sound);
                (Ok(o.renderer), Some(o.ui))
            }
            None => {
                let ra = self.options.ra_audio.clone();
                let saved = self.menu.settings().sound.clone();
                self.use_sound(boot::Sound::open(ctx.assets().root(), ra, saved));
                (boot::open_renderer(ctx, &self.options), None)
            }
        };
        let started = renderer.and_then(|renderer| {
            self.camera.set_viewport(s.width, s.height);
            self.viewport = (s.width, s.height);
            self.start.step = ground_start::Step::Samples;
            match ui {
                Some(ui) => self.hud.attach_ui(ui),
                None if behind => self.hud.attach_ui(crate::hud::ui_renderer(&renderer)()),
                None => {}
            }
            self.renderer = Some(renderer);
            if behind {
                // The menu first; the rest a step after each frame (`go_on_starting`).
                self.hud.set_hidden(true);
                return Ok(());
            }
            self.start_at_once(ctx.assets().root())
        });
        if let Err(e) = started {
            eprintln!("sf_game: cannot start the renderer: {e}");
            self.failed.store(true, Ordering::Relaxed);
            ctx.request_exit();
        }
        // The window and the renderer exist: the sim's clock may run, unless the start menu is
        // open: then it runs when a game is chosen.
        if !self.menu.is_open() {
            self.play();
        }
    }

    /// The sound that was opened becomes the game's. The menu gets the numbers of the file, to show where the player has
    /// chosen nothing, and what the player chose while the sound was being opened is applied now.
    fn use_sound(&mut self, sound: boot::Sound) {
        let boot::Sound {
            mut audio,
            fx,
            warning,
            base,
            saved,
        } = sound;
        self.menu
            .set_sound_base(base, self.options.ra_audio.clone());
        if self.menu.settings().sound != saved {
            let now = self.menu.sound_now();
            apply_mix(&mut audio, &now.mix);
            audio.enable_original_audio(&now.ra);
        }
        if let Some(w) = warning {
            eprintln!("sf_audio: {w}");
        }
        self.unit_voices = UnitVoices::new(fx.voice_config());
        self.new_announcer(fx.announce_config());
        self.fx_sound = fx;
        println!(
            "audio: {}",
            if audio.is_silent() {
                "silent (no device)"
            } else {
                "device open"
            }
        );
        self.audio = Some(audio);
    }

    /// The build pictures of the local faction for a scene that has a sidebar: read once, after that only chosen.
    fn load_build_pictures(&mut self) {
        if self.catalog.is_some() {
            let player = self.instancer.style().srgb(commands::LOCAL_PLAYER.0);
            let tint = crate::sidebar_pictures::tint(player, self.light.params());
            self.hud.set_sidebar_pictures(local_faction(), tint);
        }
    }

    /// Does the step the start is at and goes to the next. The ground is made on a thread: without `wait` the start stays
    /// at that step until it is there.
    fn start_step(&mut self, root: &std::path::Path, wait: bool) {
        use ground_start::Step;
        let Some(mut renderer) = self.renderer.take() else {
            return;
        };
        match self.start.step {
            Step::Samples => {
                // The sample count before everything that is built for it (WP0.114c): the terrain, the
                // occlusion, the haze and the bloom are then made once, not once at one sample and again here.
                self.msaa = renderer.set_msaa(self.msaa);
            }
            Step::Icons => {
                // The icon pictures, once.
                renderer.set_icon_atlas(&self.icons);
            }
            Step::Ground => {
                if !wait && !self.start.ground_may_start() {
                    self.renderer = Some(renderer);
                    return;
                }
                let job = self.start.ground.take();
                let job = job.unwrap_or_else(|| self.ground_job(&renderer));
                if !wait && !job.is_finished() {
                    self.start.ground = Some(job);
                    self.renderer = Some(renderer);
                    return;
                }
                let (made, mips) = boot::joined(job);
                renderer.set_model_mips(mips);
                self.terrain_photo = made.sources.photo.clone();
                self.terrain_splat = made.sources.splat.clone();
                self.terrain_tufts = made.sources.tufts.clone();
                self.terrain_water = made.sources.water.clone();
                self.fit_ground();
                renderer.take_ground(made);
                self.wear.resend();
                renderer.set_terrain_lod(self.lod);
            }
            Step::Marks => {
                if let Some(why) = &self.decal_note {
                    println!("decals: {why}");
                }
                self.hand_decal_atlas(&mut renderer);
                if let Some(why) = &self.smoke_note {
                    println!("smoke: {why}; drawing the placeholder flipbook");
                }
                self.hand_smoke_flipbook(&mut renderer);
                self.hand_sprite_sheet(&mut renderer);
                if let Some(layer) = self.cell_layer.take() {
                    renderer.set_cell_layer(layer);
                }
            }
            Step::Occlusion => {
                // The ambient occlusion (WP11.11i): `--ao off` or `enabled: false` in `ao_look.ron` keeps it out.
                let ao = self.reload_looks.ao;
                if self.options.ao
                    && ao.enabled
                    && let Err(e) = renderer.set_ao(Some(ao))
                {
                    eprintln!("sf_game: ambient occlusion: {e}; drawing without it");
                }
                renderer.set_ao_debug(self.options.ao_debug);
            }
            Step::Haze => {
                // The distance haze (WP11.11k): `--haze off` or `enabled: false` in `haze_look.ron` keeps it out.
                let haze = self.reload_looks.haze;
                if self.options.haze
                    && haze.enabled
                    && let Err(e) = renderer.set_haze(Some(haze))
                {
                    eprintln!("sf_game: distance haze: {e}; drawing without it");
                }
            }
            Step::Bloom => {
                // The bloom (WP11.11l): `--bloom off` or `enabled: false` in `bloom_look.ron` keeps it out.
                let bloom = self.reload_looks.bloom;
                if self.options.bloom
                    && bloom.enabled
                    && let Err(e) = renderer.set_bloom(Some(bloom))
                {
                    eprintln!("sf_game: bloom: {e}; drawing without it");
                }
            }
            Step::Models => {
                let budget = if wait {
                    Duration::MAX
                } else {
                    self.start.model_budget
                };
                if !renderer.upload_models_step(&self.instancer, budget) {
                    self.renderer = Some(renderer);
                    return;
                }
            }
            Step::Pictures => self.load_build_pictures(),
            Step::Scene => {
                // No game before its sound is there.
                self.take_sound(true);
                renderer.set_scene(&self.scene_markers());
                renderer.set_grade(*self.grade.params());
                renderer.set_lighting(self.light.lighting());
                renderer.set_haze_light(self.light.haze_colours());
                renderer.set_flash(self.light.flash());
                renderer.set_bloom_light(self.light.bloom_light());
                renderer.set_sun_shadow(self.sun_shadow());
                if crate::look_reload::watch_allowed(
                    self.options.shots.is_some(),
                    self.options.bench.is_some(),
                ) {
                    renderer.watch_shader_file(
                        root.join("shaders/scene.wgsl"),
                        Duration::from_millis(250),
                    );
                }
                if self.options.reserve {
                    let started = Instant::now();
                    renderer.reserve_units(&self.instancer);
                    let a = renderer.alloc_stats();
                    println!(
                        "renderer: reserved {} instance buffers, {:.1} MB, in {:.1} ms",
                        a.instance_buffers,
                        a.instance_bytes as f64 / 1e6,
                        started.elapsed().as_secs_f64() * 1e3
                    );
                }
                if let Some(run) = &mut self.bench {
                    run.gpu_enabled = renderer.enable_gpu_timing();
                    if !run.gpu_enabled {
                        run.gpu_note = Some(format!(
                            "{} has no timestamp queries",
                            renderer.adapter_summary()
                        ));
                    }
                    println!(
                        "bench: flight of {}, warm-up {} frames, GPU timing {}",
                        match run.opts.frames {
                            Some(n) => format!("{n} frames"),
                            None => format!("{:.0} s", run.opts.seconds),
                        },
                        bench::WARMUP_FRAMES,
                        if run.gpu_enabled { "on" } else { "n/a" }
                    );
                }
                self.hud.rebake_minimap(&renderer, &self.map);
            }
            Step::Pipelines | Step::Done => {}
        }
        self.renderer = Some(renderer);
        if self.start.step == Step::Scene {
            self.ore_view.forget();
            self.fog_applied.forget();
            self.sync_fog();
            self.show_ore();
        }
        self.start.step = self.start.step.next();
    }
}

/// The rules of the rock outcrops for this run (`--dress`).
fn scene_dress(options: &Options) -> sf_render::ground_dress::Dress {
    let mut dress = sf_render::ground_dress::Dress::embedded();
    dress.enabled &= options.dress;
    dress
}

/// Puts the models of the outcrops after the shapes `instancer` has; what does not load is reported.
fn add_dress(dress: &mut crate::ground_dress::DressBook, instancer: &mut Instancer) {
    if let Err(e) = dress.add_kit(instancer, sf_engine::AssetRoot::resolve().root()) {
        eprintln!("sf_game: the rock is drawn without its outcrops: {e}");
    }
}

/// Draw the units with the placeholder shapes of `base` and, with a pack,
/// the pack's models after them (shape `PLACEHOLDER_SHAPES + i` is model
/// `i`), with the palette and settings of `base`.
/// Put the look of the scene on the instancer: the crowd's placeholder shapes
/// and model pack, or the sandbox's size variants and role models.
fn apply_looks(
    instancer: &mut Instancer,
    looks: &Looks,
    crowd_pack: Option<&LoadedPack>,
    base: Style,
) {
    match looks.roster() {
        Some(roster) => {
            let style = roster.style(&base);
            apply_pack(instancer, roster.pack(), style);
            // The combat benchmark has the test pack's crowd next to the roles (the sandbox has none).
            if let Some(pack) = crowd_pack {
                add_pack(instancer, pack);
            }
        }
        None => apply_pack(instancer, crowd_pack, base),
    }
}

/// The shapes and models of `pack` after the ones the instancer has: model `i` of the pack is shape
/// `instancer.style().shape_count() + i` of the style before the call.
fn add_pack(instancer: &mut Instancer, pack: &LoadedPack) {
    let combined = pack.style_after(instancer.style()).ok().and_then(|style| {
        let set = instancer.models().concat(&pack.set)?;
        Some((style, set))
    });
    match combined {
        Some((style, set)) => instancer.set_style_and_models(style, set),
        None => eprintln!("sf_game: cannot add the model pack"),
    }
}

/// What a scene starts with.
struct SceneStart {
    world: World,
    looks: Looks,
    /// Entities, as the scene counts them.
    units: u32,
    /// Buildings of the crowd's base.
    buildings: u32,
    /// Units of the armed skirmish added to the crowd (WP5.6b); zero in every other scene.
    skirmish_units: u32,
    /// The structures the local player may build (WP6.2); none in the crowd scene.
    build: BuildMode,
    /// Where the camera looks at the start, in metres on the ground; `None`: the middle of the map.
    focus: Option<(f64, f64)>,
    /// What the sidebar offers (WP11.1); none in the crowd scenes, which have no sidebar.
    catalog: Option<Catalog>,
    /// The computer opponents the sim thread thinks for (WP9.1d); only the match has any.
    ais: Vec<sf_ai::Ai>,
    /// Who the game is in a save file (WP13.1e-3); only a match has one.
    identity: Option<sf_headless::savefile::Identity>,
    /// The rest of a loaded game (`--load`, WP13.1e-3): `world` and `ais` are then the restored ones.
    restored: Option<Restored>,
    /// The log the sim thread plays (`--replay`, WP13.2a); only a match has one.
    replay: Option<replay::Loaded>,
    /// The texts and zones of the mission (WP10.3a); empty outside a match.
    mission: crate::mission_notes::MissionHost,
    /// What the map's props file says of the picture alone.
    dressing: crate::matchplay::Dressing,
}

/// What a load gives the scene besides the world and the AIs.
struct Restored {
    /// The command log of the save (section `L`): the sim thread's log starts with it.
    log: Vec<sf_headless::savefile::LoggedCommand>,
    /// The ghosts and the camera (section `H`).
    host: crate::save_host::HostState,
}

/// The engine demo's scene: a crowd of placeholder wanderers and, with a model
/// pack, a base of its buildings. Unchanged since WP1.14 (the M0 benchmark is
/// measured on it).
fn crowd_scene(
    mut world: World,
    options: &Options,
    pack: Option<&LoadedPack>,
    cells: (u32, u32),
) -> SceneStart {
    let population = Population::new(pack);
    let units = options.units;
    // Spawn, tick 0, the buildings told to stay (`bench_scene`, shared with the headless twin).
    let (buildings, _) = crate::bench_scene::populate(&mut world, &population, units, cells, None);
    SceneStart {
        world,
        looks: Looks::Crowd(population),
        units,
        buildings,
        skirmish_units: 0,
        build: BuildMode::empty(),
        focus: None,
        catalog: None,
        ais: Vec::new(),
        identity: None,
        restored: None,
        replay: None,
        mission: crate::mission_notes::MissionHost::default(),
        dressing: crate::matchplay::Dressing::default(),
    }
}

/// The unit definitions of `assets/config`, or the ones compiled in when they do not load.
fn load_defs(assets: &std::path::Path) -> UnitDefs {
    let began = Instant::now();
    let defs = UnitDefs::load(&assets.join("config"), assets).unwrap_or_else(|e| {
        eprintln!("sf_game: {e}; using the unit definitions compiled in");
        UnitDefs::embedded()
    });
    lap("load_defs", began);
    defs
}

/// The roster of the unit definitions, the roles drawn with their glTF models unless `--models none`. What
/// does not load is reported and the roles are drawn as shapes.
fn load_roster(
    options: &Options,
    defs: &UnitDefs,
    style: &Style,
    icons: &IconAtlas,
    assets: &std::path::Path,
) -> Roster {
    let began = Instant::now();
    let decoded = sf_render::glb::decode_stats();
    let models_ron =
        std::fs::read_to_string(assets.join(roster::MODELS_FILE)).unwrap_or_else(|e| {
            eprintln!(
                "sf_game: {}: {e}; roles are drawn as shapes",
                roster::MODELS_FILE
            );
            String::new()
        });
    let models_ron = options.woods.models_ron(models_ron);
    let use_models = options.role_models && !models_ron.is_empty();
    // `--anim-trial` (WP11.7e-2): one role is drawn with the skinned trial rig. Only the picture's copy of
    // the definitions changes; the world was built from the original.
    let trial_defs;
    let defs = if options.anim_trial {
        trial_defs = crate::anim_book::with_trial(defs);
        &trial_defs
    } else {
        defs
    };
    // `--vehicle-trial` (WP11.8-0): the same for the heavy tank and the Blender-made model.
    let vehicle_defs;
    let defs = if options.vehicle_trial {
        vehicle_defs = crate::vehicle_trial::with_trial(defs);
        &vehicle_defs
    } else {
        defs
    };
    // `--gear-trial` (WP11.11o): the roles of `gear_trial.ron` are drawn with the test models that carry gear data.
    let gear_defs;
    let defs = if options.gear_trial {
        gear_defs = crate::vehicle_trial::with_gear_trial(defs);
        &gear_defs
    } else {
        defs
    };
    let roster =
        Roster::build(defs, style, icons, assets, &models_ron, use_models).unwrap_or_else(|e| {
            eprintln!("sf_game: {e}; roles are drawn as shapes");
            Roster::build(defs, style, icons, assets, "", false).expect("shapes alone fit")
        });
    for warning in &roster.warnings {
        eprintln!("sf_game: {warning}");
    }
    lap("Roster::build", began);
    if std::env::var_os("SF_LAPS").is_some() {
        let now = sf_render::glb::decode_stats();
        eprintln!(
            "lap   of which glb decode: {} files, {} sibling PNGs, {:.1} ms (this thread, since it began)",
            now.files - decoded.files,
            now.images - decoded.images,
            (now.micros - decoded.micros) as f64 / 1e3
        );
        let held = sf_render::glb::cache_stats();
        eprintln!(
            "lap   model cache holds {} files, {} sibling PNGs, {:.1} MiB of meshes, {:.1} MiB of textures",
            held.models,
            held.images,
            held.mesh_bytes as f64 / 1048576.0,
            held.texture_bytes as f64 / 1048576.0
        );
    }
    roster
}

/// The crowd scene with an armed skirmish (`--fight`, the combat benchmark of M0c, WP5.6b): the demo's crowd
/// exactly as `crowd_scene` makes it, with the combat of the game on the world and the waves of
/// [`crate::skirmish`] scheduled on top, drawn with the models of the roles (their muzzle anchors
/// included) next to the crowd's test pack. See `crate::bench_scene` for the world, which the tests build
/// without a window.
fn fight_scene(
    mut world: World,
    options: &Options,
    pack: Option<&LoadedPack>,
    style: &Style,
    icons: &IconAtlas,
    cells: (u32, u32),
) -> SceneStart {
    let assets = sf_engine::AssetRoot::resolve().root().to_path_buf();
    let defs = load_defs(&assets);
    world = crate::bench_scene::armed(world, &defs);
    let roster = load_roster(options, &defs, style, icons, &assets);
    // The crowd's pack models come after the roles' shapes, models and variants in the instancer.
    let first_pack_shape =
        roster.style(style).shape_count() + roster.pack().map_or(0, |p| p.set.models().len());
    let population = Population::with_pack_shapes_from(pack, first_pack_shape);
    let units = options.units;
    let (buildings, armed) =
        crate::bench_scene::populate(&mut world, &population, units, cells, Some(&defs));
    println!(
        "fight: {armed} armed units in waves at {} sites on top of {units} wanderers",
        sf_data::skirmish::Skirmish::embedded().sites.len()
    );
    SceneStart {
        world,
        looks: Looks::Roster {
            roster: Box::new(roster),
            crowd: population,
        },
        units,
        buildings,
        skirmish_units: armed,
        build: BuildMode::empty(),
        focus: None,
        catalog: None,
        ais: Vec::new(),
        identity: None,
        restored: None,
        replay: None,
        mission: crate::mission_notes::MissionHost::default(),
        dressing: crate::matchplay::Dressing::default(),
    }
}

/// The sandbox (WP3.2): units and structures of each side, spawned from the
/// unit definitions, and the looks the definitions give them. Anything that
/// goes wrong (a definition file that does not load, a role without a model)
/// is reported and the game carries on with what it has.
fn sandbox_scene(
    mut world: World,
    options: &Options,
    style: &Style,
    icons: &IconAtlas,
    cells: (u32, u32),
) -> SceneStart {
    let assets = sf_engine::AssetRoot::resolve().root().to_path_buf();
    let defs = load_defs(&assets);
    match sf_bridge::unit_table(&defs) {
        Ok(table) => {
            world = world
                .with_units(table)
                .expect("a world that has not started takes its unit table");
            // WP6.2: `BuildStructure` is checked; the sandbox itself places with `PlaceStructure`.
            // Build times: scaled here without `--harvest`, by `with_production` with it.
            world = crate::playfield::with_sandbox_buildings(world, &defs, options.harvest);
            // WP7.2 (`--harvest`): the harvesters work. Off by default, so the sandbox stands as it did.
            if options.harvest {
                world = crate::playfield::with_harvest(world, &defs);
                // WP7.3: and their ore goes into the refineries' storage.
                world = crate::playfield::with_storage(world, &defs);
                // WP7.4: and the store is the player's money; structures are paid while they go up.
                world = crate::playfield::with_money(world);
                // WP6.5: and the factories build units from queues, paid while they go up.
                world = crate::playfield::with_production(world, &defs);
                // WP6.4: and what the structures make and use is power; a shortage slows both.
                world = crate::playfield::with_power(world);
                world = crate::playfield::with_repair(world);
            }
            // WP8.1 (`--debug-fog`): the world works out what each player sees, for the debug view.
            if options.fog {
                world = crate::playfield::with_vision(world, &defs);
            }
        }
        Err(e) => eprintln!("sf_game: unit table: {e}; the sandbox stays empty"),
    }
    world = crate::playfield::with_movement(world, &defs);
    world = crate::playfield::with_combat(world, &defs);
    let roster = load_roster(options, &defs, style, icons, &assets);
    let plan = crate::sandbox::schedule(&mut world, &defs);
    // Extra placeholder wanderers (`--units`), the crowd's way.
    let crowd = Population::new(None);
    crowd.spawn(&mut world, options.units, cells);
    let mut views = Vec::new();
    let report = world.step();
    if options.harvest {
        match crate::sandbox::start_harvest(&mut world, &defs) {
            Some(setup) => println!(
                "harvest: a refinery on {:?} and {} harvesters beside the ore field round {:?}",
                setup.refinery, setup.harvesters, setup.field
            ),
            None => eprintln!("sf_game: --harvest: no room for a refinery beside an ore field"),
        }
    }
    if options.fight {
        let sent = crate::sandbox::start_fight(&mut world);
        println!("fight: {sent} armed units sent on attack-move to the other side's base");
    }
    world.snapshot().collect_into(&mut views);
    println!(
        "sandbox: {} structures and {} units placed ({} refused, {} left out), {} placeholder wanderers",
        plan.structures, plan.units, report.commands_ignored, plan.skipped, options.units
    );
    let units = views.len() as u32;
    SceneStart {
        world,
        looks: Looks::Roster {
            roster: Box::new(roster),
            crowd,
        },
        units,
        buildings: plan.structures,
        skirmish_units: 0,
        build: BuildMode::for_faction(&defs, local_faction()),
        catalog: Some(Catalog::build(
            &defs,
            local_faction(),
            crate::sidebar_view::shipped_look(),
            crate::playfield::shipped_build_speed(),
        )),
        focus: None,
        ais: Vec::new(),
        identity: None,
        restored: None,
        replay: None,
        mission: crate::mission_notes::MissionHost::default(),
        dressing: crate::matchplay::Dressing::default(),
    }
}

/// The match (WP7.6, `sf_game --match`): the map, the players, the credits and the starting objects of a
/// match file, the sandbox's controls, a static opponent and a victory or a defeat. The world has the
/// rules of the economy and of production the sandbox has with `--harvest`, and the match rules last.
/// A match file the game cannot play (a role that is not there, a player missing) stops the start.
///
/// Two parts (WP13.1e-3): [`match_fresh`] makes the world with the match's rules and its AIs, nothing placed and
/// no tick run; then [`match_start`] places the starting objects and runs the first tick, or, with `--load`,
/// [`match_restored`] restores the save onto that fresh world, which is what `World::restore` wants.
fn match_scene(
    world: World,
    options: &Options,
    style: &Style,
    icons: &IconAtlas,
    cells: (u32, u32),
) -> Result<SceneStart, String> {
    let fresh = match_fresh(world, options, style, icons, cells)?;
    match (&options.load, &options.replay) {
        (Some(path), _) => match_restored(fresh, path, options),
        (None, Some(path)) => match_replayed(fresh, path, options),
        (None, None) => {
            let waves = match &options.waves {
                Some(path) => Some((
                    crate::skirmish::from_file(path, &fresh.defs)?,
                    fresh.defs.clone(),
                )),
                None => None,
            };
            let mut start = match_start(fresh)?;
            if let Some((waves, defs)) = waves {
                let n = crate::skirmish::schedule_waves(&mut start.world, &waves, &defs, cells);
                println!("match: {n} units in {} waves (--waves)", waves.waves());
                start.skirmish_units = n;
                // No file can hold this match (`scene_sim_config`), so it is none that F5, the autosave or the last
                // match may write, nor a mission of the campaign that can be won.
                start.identity = None;
            }
            Ok(start)
        }
    }
}

/// A match before its start: what [`match_fresh`] makes.
struct MatchFresh {
    world: World,
    def: sf_data::mission::MissionDef,
    defs: UnitDefs,
    roster: Roster,
    ais: Vec<sf_ai::Ai>,
    identity: sf_headless::savefile::Identity,
}

/// The match's world with its rules (`matchplay::configure`), nothing on it and no tick run, its roster, its AIs
/// and who it is in a save file.
fn match_fresh(
    mut world: World,
    options: &Options,
    style: &Style,
    icons: &IconAtlas,
    cells: (u32, u32),
) -> Result<MatchFresh, String> {
    let assets = sf_engine::AssetRoot::resolve().root().to_path_buf();
    let defs = load_defs(&assets);
    let named = options.match_file.as_ref().and_then(Option::as_deref);
    let file = crate::matchplay::file_path(named, &assets);
    let def = crate::matchplay::load(&file)?;
    crate::matchplay::check(&def, &defs, cells, commands::LOCAL_PLAYER)?;
    // WP9.4b-2: the match as it is played, with the level's profile on every computer seat: the world takes the
    // income bonus of that profile (`ai_bonus.ron`, only the unfair level has one) and the AIs are made from it.
    let played = match options.ai_level.as_deref() {
        Some(level) => crate::matchplay::with_level(&def, level)?,
        None => def.clone(),
    };
    world = crate::matchplay::configure(world, &played, &defs)?;
    // The map props the mission names (WP11.14i); none without a props file.
    world = crate::matchplay::with_props(world, &played, &defs, &assets)?;
    let roster = load_roster(options, &defs, style, icons, &assets);
    // The computer opponents (WP9.1d). A replay feeds the commands of a file into the game, the AI's
    // included, so the AIs stay silent then: they would play on top of the log.
    // `--ai LEVEL` or the start menu's level (WP9.4c) puts that shipped profile on every computer seat.
    let mut ais = crate::matchplay::ais(&played, &defs, &assets)?;
    let ai_level = options.ai_level.as_deref();
    if let Some(level) = ai_level.filter(|l| sf_bridge::Difficulty::from_tag(l).is_none()) {
        match ai_level_line(level, &def.name, ais.len()) {
            Ok(line) => println!("{line}"),
            Err(note) => eprintln!("{note}"),
        }
    }
    if options.replay.is_some() && !ais.is_empty() {
        println!(
            "match {}: --replay: the computer opponents are not run, the file holds their commands",
            def.name
        );
        ais.clear();
    }
    let identity = save::match_identity(&file, &assets, options.ai_level.clone(), &world);
    // The mission as played: at Easy or Hard its messages are numbered differently from the file's (WP12.8-9).
    Ok(MatchFresh {
        world,
        def: played,
        defs,
        roster,
        ais,
        identity,
    })
}

/// The scene of a fresh match: the starting objects placed and the first tick run.
fn match_start(fresh: MatchFresh) -> Result<SceneStart, String> {
    let MatchFresh {
        mut world,
        def,
        defs,
        roster,
        ais,
        identity,
    } = fresh;
    let start = crate::matchplay::schedule(&mut world, &def, &defs)?;
    let report = world.step();
    if report.commands_ignored > 0 {
        return Err(format!(
            "match {}: the world refused {} of the {} starting objects (is the ground under them buildable?)",
            def.name, report.commands_ignored, start.objects
        ));
    }
    // WP10.1c: the first step has bound the named objects of the mission; one the start commands did not
    // make would count as destroyed from the first tick on, so the match does not start.
    sf_bridge::refuse_unbound_objects(&world, &sf_bridge::mission_object_names(&def))
        .map_err(|e| format!("match {}: {e}", def.name))?;
    println!(
        "match {}: {} players, {} starting objects, map {}",
        def.name,
        def.players.len(),
        start.objects,
        def.map
    );
    Ok(match_scene_start(
        world, &def, &defs, roster, ais, identity, None,
    ))
}

/// The scene of a replayed match (`--replay FILE`, WP13.2a): the match from its start, as a new one, with the
/// log the sim thread feeds into it. The file is read and checked before anything runs: a save file as a load
/// checks it (its identity and rules digest must be those of the fresh match), a record as a scenario.
fn match_replayed(
    fresh: MatchFresh,
    path: &std::path::Path,
    options: &Options,
) -> Result<SceneStart, String> {
    let mut loaded = replay::read(path, &fresh.identity, fresh.world.rules_digest())?;
    // The screenshots and `--menu` wait for `--shots-tick`; the replay holds at its end, so a later tick never comes.
    replay::check_shots_tick(options, loaded.replay.end)?;
    loaded.replay.players = fresh.world.match_players().to_vec();
    let mut start = match_start(fresh)?;
    start.replay = Some(loaded);
    Ok(start)
}

/// The scene of a loaded match (`--load FILE`, WP13.1e-3): the save restored onto the fresh world and AIs, all or
/// nothing (`sf_headless::savefile::load` refuses another match, AI level, map, rules or format).
fn match_restored(
    fresh: MatchFresh,
    path: &std::path::Path,
    options: &Options,
) -> Result<SceneStart, String> {
    let MatchFresh {
        world,
        def,
        defs,
        roster,
        ais,
        identity,
    } = fresh;
    if options.replay.is_some() {
        return Err(save::LOAD_WITH_REPLAY.to_owned());
    }
    let (loaded, host) = save::read_save(path, &identity, world, ais)?;
    println!(
        "match {}: loaded {} at tick {} ({} commands in its log, {} ghosts)",
        def.name,
        path.display(),
        loaded.world.tick().0,
        loaded.log.len(),
        host.ghosts.len()
    );
    let restored = Restored {
        log: loaded.log,
        host,
    };
    Ok(match_scene_start(
        loaded.world,
        &def,
        &defs,
        roster,
        loaded.ais,
        identity,
        Some(restored),
    ))
}

/// The scene of a match whose world is ready for the sim thread.
fn match_scene_start(
    world: World,
    def: &sf_data::mission::MissionDef,
    defs: &UnitDefs,
    roster: Roster,
    ais: Vec<sf_ai::Ai>,
    identity: sf_headless::savefile::Identity,
    restored: Option<Restored>,
) -> SceneStart {
    let mut views = Vec::new();
    world.snapshot().collect_into(&mut views);
    let units = views.len() as u32;
    let mut build = BuildMode::for_faction(defs, local_faction());
    let mut catalog = Catalog::build(
        defs,
        local_faction(),
        crate::sidebar_view::shipped_look(),
        crate::playfield::shipped_build_speed(),
    );
    crate::mission_roster::restrict(def, defs, &mut build, &mut catalog);
    SceneStart {
        world,
        looks: Looks::Roster {
            roster: Box::new(roster),
            crowd: Population::new(None),
        },
        units,
        buildings: def
            .players
            .iter()
            .flat_map(|p| &p.objects)
            .filter(|o| {
                defs.unit(&o.role)
                    .is_some_and(|d| d.category == sf_data::units::Category::Structure)
            })
            .count() as u32,
        skirmish_units: 0,
        build,
        catalog: Some(catalog),
        focus: crate::matchplay::focus_metres(def, commands::LOCAL_PLAYER),
        ais,
        identity: Some(identity),
        restored,
        replay: None,
        mission: crate::mission_notes::MissionHost::of(def),
        dressing: crate::matchplay::dressing(def, sf_engine::AssetRoot::resolve().root()),
    }
}

/// The announcer reads the facts of the base in `snap` once per tick (WP11.2c): the first snapshot of a game
/// (a new one, a restart, a load) is its baseline.
fn observe_base(
    announcer: &mut Announcer,
    snap: &SimSnapshot,
    catalog: Option<&Catalog>,
    now_ms: u64,
) {
    if announcer.is_new_tick(snap.tick().0) {
        announcer.observe(Facts::read(snap, commands::LOCAL_PLAYER, catalog), now_ms);
    }
}

/// The faction of the player at this keyboard.
fn local_faction() -> sf_data::units::Faction {
    crate::sandbox::faction_of_owner(commands::LOCAL_PLAYER.0)
        .unwrap_or(sf_data::units::Faction::Meridian)
}

/// Read the icon set from `assets/icons`. What cannot be read is reported and
/// the roles that wanted it are drawn as their base shapes.
fn load_icons() -> IconAtlas {
    let dir = sf_engine::AssetRoot::resolve().root().join("icons");
    let icons = IconAtlas::load(&dir);
    for warning in icons.warnings() {
        eprintln!("sf_game: icons: {warning}");
    }
    icons
}

fn apply_pack(instancer: &mut Instancer, pack: Option<&LoadedPack>, base: Style) {
    let Some(pack) = pack else {
        instancer.set_style(base);
        return;
    };
    let combined = pack.style_after(&base).ok().and_then(|style| {
        let set = ModelSet::from_style(&base).concat(&pack.set)?;
        Some((style, set))
    });
    match combined {
        Some((style, set)) => instancer.set_style_and_models(style, set),
        None => eprintln!("sf_game: cannot use the model pack"),
    }
}

/// Load the model pack `name` from `assets/config/models.ron`. A pack that
/// does not load is an error with the loader's message.
pub fn load_pack(name: &str) -> Result<LoadedPack, String> {
    let assets = sf_engine::AssetRoot::resolve().root().to_path_buf();
    let config = assets.join(glb::MODELS_CONFIG);
    let text =
        std::fs::read_to_string(&config).map_err(|e| format!("{}: {e}", config.display()))?;
    let started = Instant::now();
    let pack = glb::load_pack(&text, name, &assets).map_err(|e| e.to_string())?;
    println!(
        "models: pack {name}, {} models, {} part meshes, loaded in {:.1} ms",
        pack.models.len(),
        pack.set.extra_meshes().len(),
        started.elapsed().as_secs_f64() * 1000.0
    );
    Ok(pack)
}

/// What a right click does in one frame (WP6.2). Decided from the build mode at
/// the start of the frame, before any handler changes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RightClick {
    /// Build mode was active: the click puts the structure away and nothing else.
    PutAway,
    /// No build mode: the click orders the selection.
    Order,
}

impl RightClick {
    fn for_frame(build_active: bool, tool_active: bool) -> Self {
        // A Repair or Sell mode (WP6.6) and the aim of a command button (WP11.17m-5) take the order button
        // too: it leaves the mode.
        if build_active || tool_active {
            RightClick::PutAway
        } else {
            RightClick::Order
        }
    }
}

/// What Esc does in one frame with menus (WP6.6, `docs/rules/menus.md` "Esc"), when no key is awaited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EscKey {
    /// A menu is open: Esc goes to the menu (back one screen or resume).
    ToMenu,
    /// No menu, but a Repair or Sell mode or the aim of a command button is on: Esc only ends the mode.
    EndMode,
    /// No menu and no mode: Esc opens the pause menu.
    OpenPause,
}

impl EscKey {
    fn for_frame(menu_open: bool, tool_active: bool) -> Self {
        if menu_open {
            EscKey::ToMenu
        } else if tool_active {
            EscKey::EndMode
        } else {
            EscKey::OpenPause
        }
    }
}

/// Whether the fullscreen key (F11, `ToggleFullscreen`) switches the window in this frame
/// (`docs/rules/menus.md`, "Fullscreen key"): not while a menu is open, which includes the wait
/// for a key to rebind (that key press belongs to the menu).
fn fullscreen_key_works(menu_open: bool) -> bool {
    !menu_open
}

/// Whether a left (select) press on the map starts a selection pointer (click or box). Not over
/// the UI, not in build mode, and not in a Repair or Sell mode (WP6.6) or while a command button waits for
/// its target (WP11.17m-5): there the click is the mode's command and never a selection.
fn select_press_starts_selection(ui_busy: bool, build_active: bool, tool_active: bool) -> bool {
    !ui_busy && !build_active && !tool_active
}

/// What a match started with an AI level says (WP9.4c): the line on stdout with the number of computer
/// players at that level, or (`Err`) the note on stderr that the match has none, so the level changes
/// nothing.
fn ai_level_line(level: &str, match_name: &str, ais: usize) -> Result<String, String> {
    if ais == 0 {
        Err(format!(
            "sf_game: --ai {level}: the match {match_name} has no computer player, so the level changes nothing"
        ))
    } else {
        Ok(format!(
            "match {match_name}: {ais} computer player(s) at the level {level}"
        ))
    }
}

/// Which photo tiles a scene hands the renderer (`--terrain-photo`, WP11.10-0): `None` without the
/// flag (the default game draws the generated terrain), the loaded set with it, and `None` with a
/// report when the set fails to load.
fn terrain_photo_set(
    options: &Options,
    asset_root: &std::path::Path,
) -> Option<sf_render::terrain_photo::PhotoSet> {
    if !options.terrain_photo {
        return None;
    }
    match sf_render::terrain_photo::PhotoSet::load(asset_root) {
        Ok(set) => Some(set),
        Err(e) => {
            eprintln!("sf_game: --terrain-photo: {e}; the generated terrain stays");
            None
        }
    }
}

/// Which splat tiles a scene hands the renderer (`--splat`, WP11.11j1): `None` when `--splat off`,
/// when `--terrain-photo` is active (photo wins), or when `terrain_look.ron` `splat.enabled` is
/// false. On a load error, reports it and falls back to the generated terrain.
fn terrain_splat_set(
    options: &Options,
    asset_root: &std::path::Path,
) -> Option<sf_render::terrain_splat::SplatSet> {
    if !options.splat || options.terrain_photo {
        return None;
    }
    let looks = sf_render::terrain_look::TerrainLooks::embedded();
    let splat_look = looks.splat()?;
    if !splat_look.enabled {
        return None;
    }
    match sf_render::terrain_splat::SplatSet::load(asset_root, &splat_look.manifest) {
        Ok(set) => Some(set),
        Err(e) => {
            eprintln!("sf_game: --splat: {e}; the generated terrain stays");
            None
        }
    }
}

/// The photo tiles, the splat set, the grass tufts and the moving water a scene hands the renderer (WP11.11j2b,
/// WP11.19a): the tufts and the water follow the splat that was actually handed over, not the options alone.
fn terrain_sets(
    options: &Options,
    asset_root: &std::path::Path,
) -> (
    Option<sf_render::terrain_photo::PhotoSet>,
    Option<sf_render::terrain_splat::SplatSet>,
    Option<sf_render::tufts::TuftSet>,
    Option<sf_render::water::WaterLook>,
) {
    let photo = terrain_photo_set(options, asset_root);
    let splat = terrain_splat_set(options, asset_root);
    let tufts = terrain_tuft_set(options, asset_root, splat.is_some());
    let water = terrain_water_look(options, splat.is_some());
    (photo, splat, tufts, water)
}

/// The moving water a scene hands the renderer (`--water`, WP11.19a): `None` without the splat (it is drawn against the
/// splat's shores and decks), with `--water off`, or when `terrain_look.ron` `water.enabled` is false.
fn terrain_water_look(options: &Options, splat: bool) -> Option<sf_render::water::WaterLook> {
    let looks = sf_render::terrain_look::TerrainLooks::embedded();
    let look = looks.water().filter(|w| w.enabled)?;
    (options.water && splat).then(|| look.clone())
}

/// What the ground of a scene is made from: its sets ([`terrain_sets`]) and `bed`, with the moving water as low as that lies, or level without one.
fn fill_ground(
    s: &mut sf_render::GroundSources,
    options: &Options,
    asset_root: &std::path::Path,
    bed: Option<Arc<sf_render::water_bed::WaterBed>>,
) {
    (s.photo, s.splat, s.tufts, s.water) = terrain_sets(options, asset_root);
    s.water = as_it_lies(s.water.take(), bed.is_some());
    s.bed = bed;
}

/// The moving water as this scene has it: at the height of the land unless a bed was laid for it ([`crate::bridge_view::lay_water`]).
fn as_it_lies(
    water: Option<sf_render::water::WaterLook>,
    low: bool,
) -> Option<sf_render::water::WaterLook> {
    water.map(|w| if low { w } else { w.level() })
}

/// Which grass tufts a scene hands the renderer (`--tufts`, WP11.11j2): `None` without the splat (the tufts
/// are scattered from its weight mask), with `--tufts off`, or when `terrain_look.ron` `tufts.enabled` is
/// false. On a load error, reports it and draws none.
fn terrain_tuft_set(
    options: &Options,
    asset_root: &std::path::Path,
    splat: bool,
) -> Option<sf_render::tufts::TuftSet> {
    if !options.tufts || !splat {
        return None;
    }
    let looks = sf_render::terrain_look::TerrainLooks::embedded();
    let look = looks.tufts().filter(|t| t.enabled)?;
    match sf_render::tufts::TuftSet::load(asset_root, &look.manifest) {
        Ok(set) => Some(set),
        Err(e) => {
            eprintln!("sf_game: --tufts: {e}; no grass tufts");
            None
        }
    }
}

/// Where the moving water is this frame, seconds (WP11.19a): the game clock, as for [`foliage_wind`], so a paused game
/// stands it still and `--shots` gives the same picture for the same tick. "Reduce motion" holds it at 0.
fn water_time(
    reduce_motion: bool,
    anims: &crate::anim_book::AnimBook,
    tick: u64,
    alpha: f32,
) -> f64 {
    if reduce_motion {
        0.0
    } else {
        anims.clock_at(tick, alpha)
    }
}

/// The wind of the cutout foliage this frame (WP11.11g): driven by the game clock (the clock of the
/// units' clips and the decals, `AnimBook::clock_at`), never the wall clock, so a paused game stands
/// its trees still and `--shots` gives the same picture for the same tick.
fn foliage_wind(
    look: &sf_data::foliage_look::FoliageLook,
    anims: &crate::anim_book::AnimBook,
    tick: u64,
    alpha: f32,
    zoom: f32,
) -> sf_render::foliage::WindFrame {
    sf_render::foliage::WindFrame::new(look, anims.clock_at(tick, alpha), zoom)
}

#[cfg(test)]
mod tests {
    /// A missing or a broken atlas, and one without an entry of the table: the fight is puffs and discs, and says so.
    #[test]
    fn without_a_good_sprite_atlas_the_fight_is_puffs_and_discs() {
        use super::{Options, Runner};
        use crate::args::Preset;
        let parse =
            |line: &str| Options::parse(Preset::Game, line.split_whitespace().map(str::to_owned));
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let on = |o: &Options, dir: &std::path::Path| {
            Runner::make_fx(None, Runner::make_sprites(o, dir).as_ref()).has_sprites()
        };
        let game = parse("");
        assert!(on(&game, &assets));
        assert!(!on(&parse("--sprites off"), &assets));
        let dir = std::env::temp_dir().join(format!("sf_game_sprites_{}", std::process::id()));
        assert!(!on(&game, &dir), "no file");
        std::fs::create_dir_all(dir.join("fx")).unwrap();
        let png = std::fs::read(assets.join("fx/fx_atlas.png")).unwrap();
        for broken in [&png[..png.len() / 2], b"no picture"] {
            std::fs::write(dir.join("fx/fx_atlas.png"), broken).unwrap();
            assert!(!on(&game, &dir), "{} bytes", broken.len());
        }
        std::fs::remove_dir_all(&dir).unwrap();
        // The atlas is read, but the table does not find its wisp in it.
        let mut sheet = Runner::make_sprites(&game, &assets).unwrap();
        sheet.entries.retain(|e| e.name != "wisp");
        let mut fx = Runner::make_fx(None, Some(&sheet));
        assert!(!fx.has_sprites());
        // And a hit still shows something: a puff or a disc.
        let mut world =
            sf_sim::World::new(sf_sim::WorldConfig::new(1).with_map_size(8, 8)).unwrap();
        world.step();
        let snap = crate::sim_snapshot::SimSnapshot::capture(&world);
        fx.push_events(&[crate::fx_events::FxEvent {
            tick: 0,
            kind: crate::fx_events::FxKind::Death {
                wreck: true,
                structure: false,
            },
            weapon: 0,
            player: 0,
            shooter: 0,
            pos: [8.0, 8.0],
            size: 6.0,
            facing: 0,
        }]);
        let frame = crate::fx::FxFrame {
            view_proj: sf_render::glam::Mat4::IDENTITY,
            focal_px: 1000.0,
            viewport: [1920.0, 1080.0],
            model_weight: 1.0,
            reference_px: 200.0,
            icon_px: 18.0,
            dt: 0.0,
            alpha: 1.0,
        };
        fx.frame(&snap, &sf_render::FlatGround::default(), &frame);
        assert!(fx.pool_stats().spawned > 0);
    }

    /// The wind follows the game clock (sweep fix of WP11.11g): the same tick and alpha (a paused game
    /// holds both; alpha stays at 1) give the same wind however much wall time passes, and a later tick
    /// moves it.
    #[test]
    fn the_wind_follows_the_game_clock_not_the_wall_clock() {
        let look = sf_data::foliage_look::FoliageLook::embedded();
        // The game's own book at 20 ticks a second.
        let anims = crate::anim_book::new_book(None, 1.0 / 20.0);
        let paused = super::foliage_wind(&look, &anims, 120, 1.0, 0.2);
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert_eq!(super::foliage_wind(&look, &anims, 120, 1.0, 0.2), paused);
        assert_ne!(super::foliage_wind(&look, &anims, 135, 1.0, 0.2), paused);
    }

    /// The moving water follows the same clock, and "Reduce motion" holds it where it was at the start.
    #[test]
    fn the_water_follows_the_game_clock_and_reduce_motion_holds_it() {
        let anims = crate::anim_book::new_book(None, 1.0 / 20.0);
        let paused = super::water_time(false, &anims, 120, 1.0);
        assert_eq!(paused, 6.0);
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert_eq!(super::water_time(false, &anims, 120, 1.0), paused);
        assert!(super::water_time(false, &anims, 120, 0.5) < paused);
        for tick in [0, 120, 9000] {
            assert_eq!(super::water_time(true, &anims, tick, 1.0), 0.0);
        }
    }

    /// A new match started in-process follows the light of its mission (`replace_scene` calls
    /// `follow_light` with the fresh runner's light); `--grade` keeps its grade (sweep fix of WP11.11b).
    #[test]
    fn a_new_match_in_process_takes_the_light_of_its_mission() {
        use crate::grade_state::GradeState;
        use crate::light_state::LightState;
        let mut light = LightState::embedded(None).unwrap();
        let mut grade = GradeState::embedded();
        grade.choose(light.grade_name());
        assert_eq!((light.name(), grade.name()), ("clear_day", "clear_day"));
        let dusk = LightState::embedded(Some("dusk")).unwrap();
        assert!(super::follow_light(&mut light, &mut grade, false, &dusk));
        assert_eq!((light.name(), grade.name()), ("dusk", "dusk"));
        assert!(
            !super::follow_light(&mut light, &mut grade, false, &dusk),
            "no change"
        );
        // A pinned grade stays.
        let day = LightState::embedded(None).unwrap();
        assert!(super::follow_light(&mut light, &mut grade, true, &day));
        assert_eq!((light.name(), grade.name()), ("clear_day", "dusk"));
    }

    #[test]
    fn the_sim_thread_records_commands_only_with_record() {
        let parse =
            |line: &str| Options::parse(Preset::Game, line.split_whitespace().map(str::to_owned));
        assert!(sim_config(&parse("--match --record play.ron")).record_commands);
        assert!(!sim_config(&parse("--match")).record_commands);
        // The sandbox has nothing to record: the flag is dropped by the parser.
        assert!(!sim_config(&parse("--record play.ron")).record_commands);
        assert!(sim_config(&parse("--match")).start_paused);
    }

    /// WP13.1e-2: the command log is on in every match (a save needs it), `--record` or not; the sandbox, the
    /// crowd and a match fed by `--replay` keep their log as before and refuse a save.
    #[test]
    fn a_match_keeps_its_log_and_can_be_saved_other_scenes_cannot() {
        let parse =
            |line: &str| Options::parse(Preset::Game, line.split_whitespace().map(str::to_owned));
        let scene = |line: &str| {
            let options = parse(line);
            scene_sim_config(&sim_config(&options), &options)
        };
        for line in ["--match", "--match --record play.ron", "--match m1_ai"] {
            let c = scene(line);
            assert!(c.saves && c.keeps_log(), "{line}");
        }
        assert!(
            !scene("--match").record_commands,
            "--record output unchanged"
        );
        for line in [
            "--sandbox",
            "--crowd",
            "--match --replay play.ron",
            "--match --waves waves.ron",
        ] {
            let c = scene(line);
            assert!(!c.saves && !c.keeps_log(), "{line:?}");
        }
        let c = scene("--match --replay play.ron --record out.ron");
        assert!(!c.saves && c.keeps_log());
        // The viewer's controls (speed, hold, step, jump, fog) are for a replay alone (WP13.2b).
        for line in ["--match", "--match m1_ai", "--sandbox", "--crowd"] {
            assert!(!scene(line).speed_control, "{line}");
        }
        for line in [
            "--match --replay play.ron",
            "--match --replay play.ron --record out.ron",
        ] {
            assert!(scene(line).speed_control, "{line}");
        }
        // The whole map (WP11.20w-1): for a measurement, never for a match that is played.
        assert!(scene("--match --gpu-times --reveal").reveal);
        assert!(!scene("--match --reveal").reveal && !scene("--match --gpu-times").reveal);
    }

    use super::*;
    use crate::args::Preset;
    use sf_data::map::generate::generate_cells;
    use sf_sim::{Command, Kind, PlayerId, Tick};

    /// WP6.6: with a Repair or Sell mode on, the right click leaves the mode and orders nothing.
    #[test]
    fn the_right_click_that_leaves_a_repair_or_sell_mode_orders_nothing() {
        assert_eq!(RightClick::for_frame(false, true), RightClick::PutAway);
        assert_eq!(RightClick::for_frame(true, true), RightClick::PutAway);
        assert_eq!(RightClick::for_frame(false, false), RightClick::Order);
    }

    /// WP6.6: Esc with a Repair or Sell mode on only ends the mode; without a mode it opens the
    /// pause menu; with a menu open it goes to the menu, mode or not.
    #[test]
    fn esc_ends_a_repair_or_sell_mode_before_it_opens_the_pause_menu() {
        assert_eq!(EscKey::for_frame(false, true), EscKey::EndMode);
        assert_eq!(EscKey::for_frame(false, false), EscKey::OpenPause);
        assert_eq!(EscKey::for_frame(true, true), EscKey::ToMenu);
        assert_eq!(EscKey::for_frame(true, false), EscKey::ToMenu);
    }

    /// F11 switches the window only with no menu open; the settings menu with a key awaited is a
    /// menu too.
    #[test]
    fn f11_does_not_switch_the_window_while_a_menu_is_open() {
        assert!(fullscreen_key_works(false));
        assert!(!fullscreen_key_works(true));
        let mut r = runner("--sandbox");
        r.menu.open_pause();
        assert!(r.menu.is_open());
        assert!(!fullscreen_key_works(r.menu.is_open()));
    }

    /// A Restart (and a new scene from the menu) puts the sidebar back on its default tab at the top.
    #[test]
    fn a_restart_puts_the_sidebar_on_its_default_tab_at_the_top() {
        use crate::sidebar::Tab;
        use crate::sidebar_view::SidebarState;
        for outcome in [Outcome::Restart, Outcome::StartMatch, Outcome::StartSandbox] {
            let mut r = runner("--match");
            r.pristine = false;
            let moved = SidebarState {
                tab: Tab::Vehicles,
                scroll: 3,
            };
            r.hud.set_sidebar_state(moved);
            assert_ne!(r.hud.sidebar_state(), SidebarState::default());
            r.apply_to_game(vec![outcome]);
            assert_eq!(r.hud.sidebar_state(), SidebarState::default());
        }
    }

    /// WP6.6: a left click in a Repair or Sell mode never starts a selection.
    #[test]
    fn a_left_click_in_a_repair_or_sell_mode_starts_no_selection() {
        assert!(!select_press_starts_selection(false, false, true));
        assert!(select_press_starts_selection(false, false, false));
        assert!(!select_press_starts_selection(true, false, false));
        assert!(!select_press_starts_selection(false, true, false));
    }

    /// Finding 1 of the WP6.2 review: the right click that puts the structure
    /// away ends build mode inside `handle_build`, so a check made after that
    /// handler would order the selection with the same click.
    #[test]
    fn the_right_click_that_puts_the_structure_away_orders_nothing() {
        let defs = sf_data::units::UnitDefs::embedded();
        let mut build = BuildMode::for_faction(&defs, sf_data::units::Faction::Meridian);
        build.cycle();
        assert!(build.is_active());
        // The frame: decide first, then the build handler cancels.
        let right_click = RightClick::for_frame(build.is_active(), false);
        build.cancel();
        assert!(!build.is_active());
        assert_eq!(right_click, RightClick::PutAway);
        // Without build mode the same click is an order.
        assert_eq!(
            RightClick::for_frame(build.is_active(), false),
            RightClick::Order
        );
    }

    #[test]
    fn screenshots_draw_the_game_cursor_only_where_hover_puts_it() {
        let pointer = Some((300.0, 200.0));
        let hover = Some((10.0, 20.0));
        // `--shots` alone: the X pointer must not show up in the pictures.
        assert_eq!(game_cursor_at(true, None, pointer), None);
        // `--shots --hover`: the frame's cursor is the hover position.
        assert_eq!(game_cursor_at(true, hover, hover), hover);
        // Playing: the pointer, or the hover position when one was given.
        assert_eq!(game_cursor_at(false, None, pointer), pointer);
        assert_eq!(game_cursor_at(false, hover, hover), hover);
        assert_eq!(game_cursor_at(false, None, None), None);
    }

    /// The entities of the scene after tick 0, in slot order.
    fn views_of(world: &World) -> Vec<EntityView> {
        world.snapshot().iter().collect()
    }

    fn options(preset: Preset, line: &str) -> Options {
        Options::parse(preset, line.split_whitespace().map(str::to_owned))
    }

    fn world(cells: u32) -> World {
        let map = generate_cells(cells, cells, 1);
        let config = crate::bench_scene::world_config((cells, cells));
        crate::playfield::make_world(config, &map).expect("a generated map starts a world")
    }

    /// The engine demo's scene is what it was before WP3.2: the crowd, made
    /// by `Population` with the test pack, no unit table, the buildings told
    /// to stay. The benchmark (milestone M0) is measured on it.
    #[test]
    fn the_demo_scene_is_the_crowd_it_always_was() {
        let o = options(Preset::Demo, "");
        assert_eq!((o.scene, o.units), (Scene::Crowd, 5000));
        let pack = load_pack("testpack").unwrap();
        let cells = (64, 64);
        let start = crowd_scene(world(64), &o, Some(&pack), cells);
        assert!(start.world.unit_table().is_empty(), "no unit table");
        assert_eq!(start.units, 5000);
        assert!(start.buildings > 0);
        assert!(views_of(&start.world).iter().all(|v| !v.has_stats));

        // The same by hand, the way Runner::new did it before the scenes.
        let mut by_hand = world(64);
        let population = Population::new(Some(&pack));
        population.spawn(&mut by_hand, 5000, cells);
        let mut views = Vec::new();
        by_hand.step();
        by_hand.snapshot().collect_into(&mut views);
        population.plant_buildings(&mut by_hand, &views);
        let start_views = views_of(&start.world);
        let mut mine = start.world;
        for _ in 0..150 {
            mine.step();
            by_hand.step();
        }
        assert_eq!(mine.checksum_history(), by_hand.checksum_history());
        // Entities keep the shapes the population gave them.
        for v in &start_views {
            assert_eq!(start.looks.shape_of(v), population.shape_of(v.kind));
        }
    }

    #[test]
    fn the_sandbox_is_made_from_the_definitions_and_every_unit_has_a_shape() {
        let o = options(Preset::Game, "");
        assert_eq!(o.scene, Scene::Sandbox);
        let style = placeholder_style(Style::embedded());
        let start = sandbox_scene(world(128), &o, &style, &load_icons(), (128, 128));
        assert_eq!(start.world.unit_table().len(), 46);
        let (structures, units) = crate::sandbox::wanted(&UnitDefs::embedded());
        let all = (structures + units) as usize;
        assert_eq!(views_of(&start.world).len(), all);
        assert_eq!(start.units as usize, all);
        assert_eq!(start.buildings, structures);
        let roster = start.looks.roster().expect("the sandbox has a roster");
        let shapes =
            roster.style(&style).shape_count() + roster.pack().map_or(0, |p| p.set.models().len());
        for v in &views_of(&start.world) {
            assert!(v.has_stats);
            assert!(usize::from(start.looks.shape_of(v)) < shapes);
            let name = start.looks.name_of(v);
            assert_eq!(Some(name.as_str()), roster.name_of(v.kind));
            // The hit points the panel shows are the definition's.
            assert_eq!(Some(v.hp), start.world.stats_of(v.id).map(|s| s.hp));
        }
        // The same start every time.
        let again = sandbox_scene(world(128), &o, &style, &load_icons(), (128, 128));
        let (mut a, mut b) = (start.world, again.world);
        for _ in 0..30 {
            a.step();
            b.step();
        }
        assert_eq!(a.checksum_history(), b.checksum_history());
    }

    #[test]
    fn extra_placeholder_wanderers_join_the_sandbox_and_are_not_roles() {
        let o = options(Preset::Game, "--units 200");
        let style = placeholder_style(Style::embedded());
        let mut start = sandbox_scene(world(128), &o, &style, &load_icons(), (128, 128));
        let all = {
            let (a, b) = crate::sandbox::wanted(&UnitDefs::embedded());
            (a + b) as usize
        };
        let views = views_of(&start.world);
        assert_eq!(views.len(), all + 200);
        let (roles, crowd): (Vec<&EntityView>, Vec<&EntityView>) =
            views.iter().partition(|v| v.has_stats);
        assert_eq!((roles.len(), crowd.len()), (all, 200));
        // The wanderers keep the demo's shapes, whatever role shares their kind.
        for v in &crowd {
            assert!(v.kind.0 < 3);
            assert_eq!(usize::from(start.looks.shape_of(v)), usize::from(v.kind.0));
            assert_eq!(start.looks.name_of(v), format!("placeholder {}", v.kind.0));
        }
        // And they wander; the roles do not.
        let before = views_of(&start.world);
        for _ in 0..40 {
            start.world.step();
        }
        let after = views_of(&start.world);
        for (a, b) in before.iter().zip(&after) {
            assert_eq!(a.pos != b.pos, !a.has_stats, "{:?}", a.kind);
        }
    }

    #[test]
    fn models_none_draws_the_roles_as_shapes() {
        let o = options(Preset::Game, "--models none");
        let style = placeholder_style(Style::embedded());
        let start = sandbox_scene(world(128), &o, &style, &load_icons(), (128, 128));
        let roster = start.looks.roster().unwrap();
        assert!(roster.pack().is_none());
        assert!(!views_of(&start.world).is_empty());
    }

    #[test]
    fn a_unit_can_still_be_spawned_into_the_sandbox_through_the_queue() {
        let o = options(Preset::Game, "");
        let style = placeholder_style(Style::embedded());
        let mut start = sandbox_scene(world(128), &o, &style, &load_icons(), (128, 128));
        let tick = start.world.tick();
        let before = start.world.len();
        start
            .world
            .schedule(
                tick,
                PlayerId(0),
                Command::SpawnUnit {
                    kind: Kind(20),
                    pos: sf_math::Vec2::from_ints(3, 3),
                    owner: PlayerId(0),
                },
            )
            .unwrap();
        assert_eq!(tick, Tick(1));
        let report = start.world.step();
        assert_eq!(report.commands_executed, 1);
        assert_eq!(start.world.len(), before + 1);
    }

    // ---- WP11.5a: pause, restart, the start menu ----

    const WAIT: Duration = Duration::from_secs(120);

    /// A runner as `sf_game` builds one, without a window, its sim stepped by hand.
    fn runner(line: &str) -> Runner {
        let o = options(Preset::Game, line);
        let map = make_map(&o).expect("the map loads");
        Runner::with_sim(
            o,
            map,
            sf_render::TerrainConfig::embedded().lod,
            None,
            Arc::new(AtomicBool::new(false)),
            SimConfig::manual(),
        )
        .expect("the runner starts")
    }

    /// The result of starting a runner on `line`: the error when the start is refused.
    fn try_runner(line: &str) -> Result<Runner, String> {
        let o = options(Preset::Game, line);
        let map = make_map(&o)?;
        Runner::with_sim(
            o,
            map,
            sf_render::TerrainConfig::embedded().lod,
            None,
            Arc::new(AtomicBool::new(false)),
            SimConfig::manual(),
        )
    }

    /// A mission file of the repository, by path under `assets/scenarios`.
    fn mission_path(name: &str) -> String {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/scenarios")
            .join(name)
            .display()
            .to_string()
    }

    /// WP10.1c, through a real `Runner` (`--match FILE`): the game gives the world the trigger rules of the
    /// mission, so `trigger_hold` (`Once Time(600) -> Win(0)`) has no result after 600 ticks run and is won by
    /// player 0 in the step of tick 600; the default match has no trigger rules and no result.
    #[test]
    fn a_runner_plays_a_trigger_mission_to_its_win() {
        let hold = runner(&format!(
            "--match {}",
            mission_path("trigger_hold_defs/mission.ron")
        ));
        run_ticks(&hold, 599);
        assert_eq!(hold.sim.latest().tick(), Tick(600));
        assert_eq!(hold.sim.latest().match_result(), None);
        run_ticks(&hold, 1);
        assert_eq!(
            hold.sim.latest().match_result(),
            Some(sf_sim::MatchResult {
                tick: Tick(600),
                verdict: sf_sim::Verdict::Won(PlayerId(0)),
            })
        );
        // The same ticks of the default match decide nothing.
        let default = runner("--match");
        run_ticks(&default, 600);
        assert_eq!(default.sim.latest().match_result(), None);
    }

    /// WP11.17i part two: a match opens with its base in the middle of the play rectangle, not of the
    /// window, once, at the first frame; `--focus` stays exact and so does a loaded game's camera.
    #[test]
    fn a_match_opens_with_its_base_in_the_middle_of_the_play_rectangle() {
        let mut r = runner("--match");
        let base = r.opening.expect("a match has a base to open on");
        // Until the first frame the camera stands on the base itself.
        assert!(
            (r.camera.focus() - base).length() < 0.01,
            "{:?}",
            r.camera.focus()
        );
        let mut expected = r.camera.clone();
        r.hud
            .centre_camera(&mut expected, base, r.viewport, 1.0, r.has_deck());
        // The frame's own path, which the window's `render` takes too.
        let stats = r.frame_stats(Instant::now(), 1.0);
        assert!(stats.sidebar.is_some(), "a match has a deck");
        assert!(r.opening.is_none(), "once");
        let moved = r.camera.focus();
        assert!(
            (moved - base).length() > 1.0,
            "the base moved up from the window's middle"
        );
        assert_eq!(moved, expected.focus());
        // A second frame changes nothing.
        r.frame_stats(Instant::now(), 1.0);
        assert_eq!(r.camera.focus(), moved);
        // An exact `--focus` is left alone.
        let r = runner("--match --focus 100,100");
        assert!(r.opening.is_none());
        assert_eq!(r.camera.focus(), DVec2::new(100.0, 100.0));
    }

    /// WP12.8-4: a mission with teams starts, and one whose team has a wrong name in it is refused with the
    /// team and the name, as a load error and not a panic: `Runner::with_sim` returns it.
    #[test]
    fn a_mission_with_a_wrong_team_is_refused_by_the_game_naming_it() {
        let good = mission_path("goal_roles_defs/mission_teams.ron");
        assert!(try_runner(&format!("--match {good}")).is_ok());
        let text = std::fs::read_to_string(&good).unwrap();
        let dir = save_tests::scratch("wrong_teams");
        for (i, (from, to, words)) in [
            // The owner does not take part in the match.
            ("owner: 0", "owner: 5", ["teams[0] \"raid\"", "owner 5"]),
            // A unit class that does not exist.
            (
                "(\"light_tank\", 1)",
                "(\"ghost_tank\", 1)",
                ["teams[0] \"raid\" members[0]", "\"ghost_tank\""],
            ),
            // A place that does not exist.
            (
                "orders: []",
                "orders: [MoveTo(zone: \"nowhere\")]",
                ["teams[0] \"raid\" orders[0]", "\"nowhere\""],
            ),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(text.matches(from).count(), 1, "{from}");
            let path = dir.join(format!("wrong_{i}.ron"));
            std::fs::write(&path, text.replace(from, to)).unwrap();
            let e = match try_runner(&format!("--match {}", path.display())) {
                Ok(_) => panic!("{to} must not start"),
                Err(e) => e,
            };
            for w in words {
                assert!(e.contains(w), "{to}: {e}");
            }
        }
    }

    /// WP10.1c: after the first step the game refuses a mission whose named object the start commands did not
    /// make (here: player 1's "hq" is told to stand on another cell than the one the trigger rules were built
    /// for), naming it; the match does not start.
    #[test]
    fn an_unbound_named_object_stops_the_game_from_starting() {
        let o = options(
            Preset::Game,
            &format!("--match {}", mission_path("trigger_hold_defs/mission.ron")),
        );
        let map = make_map(&o).unwrap();
        let cells = map.size_in_cells();
        let style = placeholder_style(Style::embedded());
        let fresh = || {
            let config = crate::bench_scene::world_config(cells);
            let world = crate::playfield::make_world(config, &map).unwrap();
            match_fresh(world, &o, &style, &load_icons(), cells).unwrap()
        };
        // As configured the match starts.
        assert!(match_start(fresh()).is_ok());
        let mut fresh = fresh();
        fresh.def.players[1].objects[0].cell = (60, 14);
        let e = match match_start(fresh) {
            Ok(_) => panic!("an unbound named object must stop the start"),
            Err(e) => e,
        };
        assert!(
            e.contains("\"hq\"") && e.contains("not made by the start commands"),
            "{e}"
        );
    }

    /// WP13.1e-2, through a `Runner`: the match it starts (with `--match`, and from the start menu over a
    /// sandbox) keeps the full log and answers a save; the sandbox refuses.
    #[test]
    fn a_runner_match_keeps_its_log_and_saves_a_sandbox_refuses() {
        use crate::sim_thread::SimSaveError;
        let mut sandbox = runner("--sandbox");
        assert_eq!(sandbox.sim.save(WAIT), Err(SimSaveError::NotAMatch));
        let check = |r: &Runner| {
            run_ticks(r, 3);
            let at = r.sim.send(PlayerId(0), Command::Stop { ids: Vec::new() });
            let parts = r.sim.save(WAIT).expect("a match saves");
            assert!(
                parts
                    .log
                    .iter()
                    .any(|c| c.player == PlayerId(0) && c.effective == at),
                "the command is in the log without --record"
            );
        };
        check(&runner("--match"));
        sandbox.begin(Some(Scene::Match), None);
        assert_eq!(sandbox.options.scene, Scene::Match);
        check(&sandbox);
    }

    /// Steps the runner's sim `ticks` ticks and returns the checksum of the world after them.
    fn run_ticks(runner: &Runner, ticks: u64) -> (u64, Tick) {
        let target = Tick(runner.sim.latest().tick().0 + ticks);
        runner.sim.advance(ticks as u32);
        let snap = runner.sim.wait_for_tick(target, WAIT).expect("ticks run");
        (snap.checksum().expect("a checksum"), snap.tick())
    }

    /// A move order for every unit of the local player, sent the way a right-click sends it.
    fn order_everyone(runner: &Runner) {
        let ids: Vec<_> = runner
            .sim
            .latest()
            .views()
            .iter()
            .filter(|v| v.has_stats && v.owner == commands::LOCAL_PLAYER)
            .map(|v| v.id)
            .collect();
        assert!(!ids.is_empty(), "the local player has units to order");
        commands::issue(
            &runner.sim,
            Command::Order {
                ids,
                order: sf_sim::Order::Move(sf_math::Vec2::from_ints(60, 60)),
                queued: false,
            },
        );
    }

    /// WP6.9: the runner's sidebar tab follows a selection that changes to hold an own factory, and
    /// a tab picked by hand afterwards stays on later frames until the selection changes again.
    #[test]
    fn the_sidebar_tab_follows_a_selection_change_and_not_later_frames() {
        // `--harvest` turns production on, so the sandbox's barracks and workshop are factories.
        let mut r = runner("--sandbox --harvest");
        // The sandbox base goes up over its first ticks; step until an own factory stands.
        let factory_stands = |r: &Runner| {
            r.snap.views().iter().any(|v| {
                let mut sel = Selection::new(commands::LOCAL_PLAYER);
                sel.click(&r.snap, Some(v.id), false);
                v.owner == commands::LOCAL_PLAYER
                    && crate::rally::selected_factories(&r.snap, &sel).count() == 1
            })
        };
        r.snap = r.sim.latest();
        for _ in 0..100 {
            if factory_stands(&r) {
                break;
            }
            run_ticks(&r, 20);
            r.snap = r.sim.latest();
        }
        let own: Vec<_> = r
            .snap
            .views()
            .iter()
            .filter(|v| v.owner == commands::LOCAL_PLAYER)
            .map(|v| v.id)
            .collect();
        let pick = |r: &Runner, id| {
            let mut sel = Selection::new(commands::LOCAL_PLAYER);
            sel.click(&r.snap, Some(id), false);
            sel
        };
        let factories: Vec<_> = own
            .iter()
            .filter_map(|&id| {
                let sel = pick(&r, id);
                (crate::rally::selected_factories(&r.snap, &sel).count() == 1).then_some(sel)
            })
            .collect();
        assert!(!factories.is_empty(), "the sandbox base has an own factory");
        let first = factories[0].clone();
        r.selection = first;
        r.follow_selection_tab();
        let followed = r.hud.sidebar_tab();
        // The player picks another tab by hand; later frames with the same selection leave it.
        let other = [
            crate::sidebar::Tab::Structures,
            crate::sidebar::Tab::Infantry,
        ]
        .into_iter()
        .find(|&t| t != followed)
        .unwrap();
        r.hud.show_sidebar_tab(other);
        for _ in 0..3 {
            r.follow_selection_tab();
            assert_eq!(r.hud.sidebar_tab(), other, "no follow without a change");
        }
        // A new selection holding the factory: the tab follows again.
        r.selection = Selection::new(commands::LOCAL_PLAYER);
        r.follow_selection_tab();
        r.selection = factories[0].clone();
        r.follow_selection_tab();
        assert_eq!(r.hud.sidebar_tab(), followed);
    }

    /// Restart builds the world again from the same setup: after a game that had its own commands and
    /// ticks, the checksum at tick N is the one of a fresh start, for the sandbox and for the match.
    #[test]
    fn a_restart_equals_a_fresh_start() {
        for line in ["--sandbox", "--match", "--match m1_ai"] {
            let reference = runner(line);
            let start = reference.sim.latest().tick();
            let (fresh, at) = run_ticks(&reference, 40);
            let mut played = runner(line);
            // The match gives the local player no unit to order (a construction centre only); its
            // opponent's harvester works on its own, so the game goes its own way all the same.
            if line == "--sandbox" {
                order_everyone(&played);
            }
            let (changed, _) = run_ticks(&played, 25);
            if line == "--sandbox" {
                assert_ne!(
                    changed,
                    run_ticks(&runner(line), 25).0,
                    "{line}: the order changed the game"
                );
            }
            assert!(played.sim.latest().tick().0 >= 25);
            // The menu's Restart, through the runner's own path.
            let left = played.apply_to_game(vec![Outcome::Restart]);
            assert!(left.is_empty());
            assert_eq!(
                played.sim.latest().tick(),
                start,
                "{line}: the new world is at the tick a fresh one starts at"
            );
            let (again, tick) = run_ticks(&played, 40);
            assert_eq!(tick, at, "{line}");
            assert_eq!(again, fresh, "{line}: the restarted game is the fresh one");
            // The AI of the match file is made again with the world: it thought as often as a fresh one did.
            assert_eq!(
                played.sim.counters().thinks,
                reference.sim.counters().thinks,
                "{line}: the restarted game has a fresh AI"
            );
        }
    }

    /// WP9.1d: the runner's own match scene gives the sim thread the computer opponent of the match file
    /// (`--match m1_ai`, a bare name under assets/matches): player 1 thinks at the ticks 7, 17, 27 and 37 of
    /// the first 40 ticks and the world is another one than the default match's, while the default match
    /// has no AI and no think. With `--replay` the AIs stay out (the record holds their commands).
    #[test]
    fn the_match_scene_hands_the_ai_of_the_match_file_to_the_sim_thread() {
        let with_ai = runner("--match m1_ai");
        let default = runner("--match");
        let (ai_sum, tick) = run_ticks(&with_ai, 40);
        let (default_sum, same_tick) = run_ticks(&default, 40);
        assert_eq!(tick, same_tick);
        assert_eq!(
            with_ai.sim.counters().thinks,
            4,
            "the thinks at 7, 17, 27, 37"
        );
        assert_eq!(default.sim.counters().thinks, 0);
        assert_ne!(
            ai_sum, default_sum,
            "the AI's first build at tick 17 changed the world"
        );
        // A record is replayed without them: the file's AI is not run.
        let dir = std::env::temp_dir().join(format!("sf_runner_replay_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let record = dir.join("empty.ron");
        std::fs::write(&record, crate::record::without_commands(100)).unwrap();
        let replaying = runner(&format!("--match m1_ai --replay {}", record.display()));
        run_ticks(&replaying, 40);
        assert_eq!(replaying.sim.counters().thinks, 0, "no AI under --replay");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// WP9.4c: `--ai LEVEL` gives the computer player of the match the shipped profile of that level. The
    /// easy profile thinks every 40 ticks, hard every 20 (WP9.4d) and normal every 10, so the number of
    /// thinks in 600 ticks tells the three apart, and the worlds of the three levels differ after 600 ticks; with
    /// no `--ai` the match file's profile (normal) plays, exactly as the level `normal` does.
    #[test]
    fn ai_level_puts_the_shipped_profile_on_the_computer_player() {
        let thinks_and_sum = |line: &str| {
            let r = runner(line);
            let (sum, _) = run_ticks(&r, 600);
            (r.sim.counters().thinks, sum)
        };
        let file = thinks_and_sum("--match m1_ai");
        let easy = thinks_and_sum("--match m1_ai --ai easy");
        let normal = thinks_and_sum("--match m1_ai --ai normal");
        let hard = thinks_and_sum("--match m1_ai --ai hard");
        assert_eq!(file, normal, "no flag = the profile of the file = normal");
        assert!(
            easy.0 < normal.0,
            "easy thinks every 40 ticks: {easy:?} {normal:?}"
        );
        assert!(
            easy.0 < hard.0 && hard.0 < normal.0,
            "hard thinks every 20 ticks, between easy and normal: {easy:?} {hard:?} {normal:?}"
        );
        assert!(
            easy.1 != normal.1 && normal.1 != hard.1 && easy.1 != hard.1,
            "three levels, three worlds: {easy:?} {normal:?} {hard:?}"
        );
        // A match with no computer player ignores the level (and says so on stderr).
        let (thinks, _) = thinks_and_sum("--match --ai hard");
        assert_eq!(thinks, 0);
    }

    /// The match of `line` before its start (`match_fresh`: its world with the rules, its AIs, no tick run).
    fn fresh_match(line: &str) -> MatchFresh {
        let o = options(Preset::Game, line);
        let map = make_map(&o).expect("the map loads");
        let cells = map.size_in_cells();
        let world = crate::playfield::make_world(crate::bench_scene::world_config(cells), &map)
            .expect("the world");
        let style = placeholder_style(Style::embedded());
        match_fresh(world, &o, &style, &load_icons(), cells).expect("the match is made")
    }

    /// WP9.4b-2: the income bonus of the level reaches the world of the game (`match_fresh`): the unfair level
    /// gives the computer player (1) the number of `ai_bonus.ron` and the human (0) nothing; every other level
    /// and no level at all leave the world as it was (same rules digest as the file's own profile), and the
    /// bonus changes the digest. The profile the AI plays is hard's (the level cheats in credits only).
    #[test]
    fn the_unfair_level_gives_the_computer_player_its_income_bonus() {
        let bonus = |line: &str| {
            let f = fresh_match(line);
            (
                f.world.income_bonus(PlayerId(0)),
                f.world.income_bonus(PlayerId(1)),
                f.world.rules_digest(),
                f.ais[0].digest(),
            )
        };
        let unfair = bonus("--match m1_ai --ai unfair");
        assert_eq!((unfair.0, unfair.1), (0, 250));
        let file = bonus("--match m1_ai");
        for line in [
            "--match m1_ai --ai easy",
            "--match m1_ai --ai normal",
            "--match m1_ai --ai hard",
        ] {
            let other = bonus(line);
            assert_eq!((other.0, other.1), (0, 0), "{line}");
            assert_eq!(other.2, file.2, "{line}: no bonus, the same rules digest");
        }
        assert_eq!((file.0, file.1), (0, 0));
        assert_ne!(unfair.2, file.2, "the bonus is part of the rules digest");
        // The unfair AI plays hard's numbers under its own name: its digest differs from hard's by the name only.
        assert_ne!(unfair.3, bonus("--match m1_ai --ai hard").3);
    }

    /// WP9.4b-2 (follow-up of review #207): the world of a game is built on a thread with the 1 MiB stack of the
    /// Windows main thread. `Runner::build` (`make_world`, `match_fresh` with `matchplay::configure`, the sim
    /// thread's hand-over) is the path that grew with every `with_*` step; the unfair level adds one more.
    /// An overflow aborts the test process, which fails the test as a panic does. Linux frames are a little
    /// smaller than the MSVC ones, so 1 MiB here keeps a margin under the 2 MiB of a Windows test thread.
    #[test]
    fn a_match_is_built_on_a_small_stack() {
        let built = std::thread::Builder::new()
            .name("small_stack".into())
            .stack_size(1024 * 1024)
            .spawn(|| {
                let fresh = fresh_match("--match m1_ai --ai unfair");
                let bonus = fresh.world.income_bonus(PlayerId(1));
                drop(fresh);
                let r = runner("--match m1_ai --ai unfair");
                (bonus, r.sim.latest().tick())
            })
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(built, (250, Tick(1)));
    }

    /// WP9.4c: the start menu's match against the computer is `m1_ai` at the level the menu showed; a
    /// restart keeps the level; the plain "Match" afterwards is the match with no computer player.
    #[test]
    fn the_start_menu_starts_the_match_against_the_computer_at_the_chosen_level() {
        let mut r = runner("");
        assert!(r.pristine);
        let left = r.apply_to_game(vec![Outcome::StartAiMatch { level: "easy" }]);
        assert!(left.is_empty());
        assert_eq!(r.options.scene, Scene::Match);
        assert_eq!(
            r.options.match_file,
            Some(Some(crate::ai_level::AiLevels::embedded().ai_match_path()))
        );
        assert_eq!(r.options.ai_level.as_deref(), Some("easy"));
        assert!(!r.pristine && !r.options.menu);
        run_ticks(&r, 200);
        let easy_thinks = r.sim.counters().thinks;
        assert!(easy_thinks > 0 && easy_thinks < 20, "{easy_thinks}");
        // A restart is the same match at the same level.
        r.apply_to_game(vec![Outcome::Restart]);
        assert_eq!(r.options.ai_level.as_deref(), Some("easy"));
        run_ticks(&r, 200);
        assert_eq!(r.sim.counters().thinks, easy_thinks);
        // Another level from the start menu is a new match at that level.
        r.apply_to_game(vec![Outcome::StartAiMatch { level: "hard" }]);
        assert_eq!(r.options.ai_level.as_deref(), Some("hard"));
        run_ticks(&r, 200);
        assert!(r.sim.counters().thinks > easy_thinks);
        // The plain match has no computer player and no level.
        r.apply_to_game(vec![Outcome::StartMatch]);
        assert_eq!(
            (r.options.match_file.clone(), r.options.ai_level.clone()),
            (Some(None), None)
        );
        run_ticks(&r, 200);
        assert_eq!(r.sim.counters().thinks, 0);
    }

    /// WP9.4c: the pristine scene under the start menu is reused only when it is the match asked for. A
    /// pristine `m1_ai` at one level (or at the file's own profile), or a pristine plain match, followed by
    /// "Match against the computer" at another level builds the match at that level.
    #[test]
    fn a_pristine_match_at_another_level_is_not_reused_for_the_match_against_the_computer() {
        let thinks_after = |line: &str, level: &'static str| {
            let mut r = runner(line);
            assert!(r.pristine, "{line}");
            r.apply_to_game(vec![Outcome::StartAiMatch { level }]);
            assert_eq!(r.options.ai_level.as_deref(), Some(level), "{line}");
            run_ticks(&r, 200);
            r.sim.counters().thinks
        };
        let easy = thinks_after("--menu start", "easy");
        let normal = thinks_after("--menu start", "normal");
        assert!(easy > 0 && easy < normal, "{easy} {normal}");
        // The file's own profile is normal; easy must be played.
        assert_eq!(thinks_after("--menu start --match m1_ai", "easy"), easy);
        assert_eq!(
            thinks_after("--menu start --match m1_ai --ai hard", "easy"),
            easy
        );
        assert_eq!(
            thinks_after("--menu start --match m1_ai --ai easy", "normal"),
            normal
        );
        // The plain match has no computer player; the match against the computer has one.
        assert_eq!(thinks_after("--menu start --match", "easy"), easy);
        // The plain match with a level given still has no computer player: it is not the match asked for.
        assert_eq!(thinks_after("--menu start --match --ai easy", "easy"), easy);
        // The same match at the same level is reused, and plays that level.
        assert_eq!(
            thinks_after("--menu start --match m1_ai --ai easy", "easy"),
            easy
        );
    }

    /// WP9.4c: a pristine named match file (`m1_ai`, with its computer player) is not the plain match:
    /// "Match" builds the default match file with no computer player.
    #[test]
    fn a_pristine_named_match_file_is_not_reused_for_the_plain_match() {
        let mut r = runner("--menu start --match m1_ai");
        assert!(r.pristine);
        r.apply_to_game(vec![Outcome::StartMatch]);
        assert_eq!(
            (r.options.match_file.clone(), r.options.ai_level.clone()),
            (Some(None), None)
        );
        run_ticks(&r, 200);
        assert_eq!(r.sim.counters().thinks, 0);
    }

    /// WP9.4c: the level chosen in the start menu is written to the settings file at once.
    #[test]
    fn the_chosen_ai_level_is_saved_at_once() {
        let dir = std::env::temp_dir().join(format!("sf_ai_level_save_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.ron");
        let mut r = runner("");
        r.store = crate::settings::Store::new(Some(file.clone()));
        r.menu.open_start();
        let outs = r
            .menu
            .handle(crate::menu::Event::Click(crate::menu::Item::CycleAiLevel));
        assert_eq!(outs, [Outcome::Changed(Change::AiLevel)]);
        assert!(r.apply_change_without_window(Change::AiLevel));
        let text = std::fs::read_to_string(&file).expect("saved");
        assert!(text.contains("\"hard\""), "{text}");
        // Other changes need the window and are left to `apply_change`.
        assert!(!r.apply_change_without_window(Change::UiScale));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// WP9.4c: `--ai` on a match with no computer player says so on stderr; with one it says the level.
    #[test]
    fn an_ai_level_on_a_match_without_a_computer_player_is_noted() {
        let note = ai_level_line("hard", "m1", 0).unwrap_err();
        assert!(
            note.contains("no computer player") && note.contains("hard"),
            "{note}"
        );
        assert_eq!(
            ai_level_line("easy", "m1_ai", 1),
            Ok("match m1_ai: 1 computer player(s) at the level easy".to_owned())
        );
    }

    /// Restart keeps the match file or the sandbox it was started with: the match is still the match.
    #[test]
    fn a_restart_keeps_the_scene_and_the_match_file() {
        let mut r = runner("--match");
        let credits = r.sim.latest().credits_of(commands::LOCAL_PLAYER);
        assert!(credits.is_some(), "the match has money rules");
        let cells = r.cells;
        r.apply_to_game(vec![Outcome::Restart]);
        assert_eq!(r.options.scene, Scene::Match);
        assert_eq!(r.options.match_file, Some(None));
        assert_eq!(r.cells, cells);
        assert_eq!(r.sim.latest().credits_of(commands::LOCAL_PLAYER), credits);
        assert!(r.catalog.is_some());
        let mut s = runner("--sandbox");
        s.apply_to_game(vec![Outcome::Restart]);
        assert_eq!(s.options.scene, Scene::Sandbox);
        assert!(
            s.sim.latest().credits_of(commands::LOCAL_PLAYER).is_none(),
            "the sandbox has no money rules"
        );
    }

    /// The start menu: the scene under it is the sandbox, held; "Match" builds the match, "Sandbox"
    /// on a scene nobody has played takes it as it is.
    #[test]
    fn the_start_menu_chooses_the_scene() {
        let mut r = runner("");
        assert!(r.options.menu && r.menus && r.menu.is_open());
        assert_eq!(r.options.scene, Scene::Sandbox);
        assert!(r.pristine);
        let before = r.sim.latest();
        let left = r.apply_to_game(vec![Outcome::StartSandbox]);
        assert!(left.is_empty() && !r.pristine);
        assert!(
            Arc::ptr_eq(&before, &r.sim.latest()),
            "the sandbox nobody played is not built again"
        );
        let mut m = runner("");
        m.apply_to_game(vec![Outcome::StartMatch]);
        assert_eq!(m.options.scene, Scene::Match);
        assert!(!m.options.menu);
        assert!(m.sim.latest().credits_of(commands::LOCAL_PLAYER).is_some());
        assert!(m.catalog.is_some() && !m.pristine);
        // From a played game, "Sandbox" is a new sandbox.
        m.apply_to_game(vec![Outcome::StartSandbox]);
        assert_eq!(m.options.scene, Scene::Sandbox);
        assert!(m.sim.latest().credits_of(commands::LOCAL_PLAYER).is_none());
    }

    /// Pausing is not a command: a held sim steps no tick, and after the release the world is the one
    /// of a run that was never held.
    #[test]
    fn pausing_holds_the_sim_and_resuming_goes_on_where_it_was() {
        let (straight, straight_tick) = run_ticks(&runner("--sandbox"), 30);
        let mut r = runner("--sandbox");
        run_ticks(&r, 10);
        let held_at = r.sim.latest().tick();
        assert!(r.apply_to_game(vec![Outcome::Paused]).is_empty());
        // Asking for ticks of a held sim runs none.
        r.sim.advance(50);
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(r.sim.latest().tick(), held_at, "held: no tick ran");
        assert!(r.apply_to_game(vec![Outcome::Resumed]).is_empty());
        let (resumed, tick) = run_ticks(&r, 20);
        assert_eq!(
            (resumed, tick),
            (straight, straight_tick),
            "after the pause the world is the one of a run that never stopped"
        );
    }

    /// The outcomes that need the window are not the runner's to do on its own: they are handed back.
    #[test]
    fn the_outcomes_for_the_window_are_handed_back_not_swallowed() {
        let mut r = runner("--sandbox");
        let left = r.apply_to_game(vec![
            Outcome::Quit,
            Outcome::Changed(Change::Palette),
            Outcome::Resumed,
        ]);
        assert_eq!(left, [Outcome::Quit, Outcome::Changed(Change::Palette)]);
    }
}
