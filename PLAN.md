# Staalfront — build plan

*Working title. A real-time strategy game in Rust, 2.5D, with seamless zooming from
close-up to the whole map and cartoon cutscenes. Inspired by the game rules of
Command & Conquer: Red Alert, without its name, world, units or media.*

Drawn up 14-10-2026. Source: `docs/red-alert-analysis.md` (functional analysis of
the EA source code). Execution: see §12.

---

## 0. Decisions up front (record before phase 0)

| # | Question | Proposal | Why |
|---|---|---|---|
| B1 | Engine | **Own thin engine on wgpu + winit**, no off-the-shelf engine (see §1.0) | An RTS has one camera, one kind of world and thousands of identical objects: exactly what you control tightly yourself with instancing. Full control over determinism, tick order and memory. |
| B2 | What "2.5D" means here | **True 3D world, fixed camera angle, low-poly models** | Sprites (like the original) get ugly with seamless zooming. 3D models stay sharp up close and simplify cleanly from afar. Gameplay stays flat (2D grid). |
| B3 | Simulation | **Deterministic, fixed tick (20 Hz), fixed-point math, separate from rendering** | Enables replays, saving, multiplayer (lockstep) and automated tests. Adding it afterwards is nearly impossible. |
| B4 | Cutscenes | **In-engine cartoon player (cutout/vector animation, scripted) + video as fallback (deferred, WP12.4)** | Small, sharp at any resolution, lip-sync and translation adjustable afterwards. See §9. |
| B5 | License of the source-code reference | **Clean-room**: use only the functional analysis, never read-and-retype EA code | EA code is GPL; copying it verbatim makes Staalfront GPL. Own name, units, graphics, music are mandatory (trademark). Exception for original audio: B11. Since 26-10-2026 `onderzoeker` and `reviewer` may check single facts against EA/OpenRA sources and pass them on in their own words, never text, tables or code; a builder never reads those sources and may write a single checked fact into the repo, but never a list or table taken over as a whole or in its structure (docs/conventions.md §8). |
| B6 | Where it is built | **GitHub + cloud agents + laptop**, never on the home server (see §13) | The home server runs live services and has no room (RAM, GPU) for a Rust game build. |
| B7 | Target platform v1 | Windows + Linux desktop. Web and macOS later. | Mouse + keyboard; an RTS on a phone is a different game. |
| B8 | Language of the game | **English** (menus, UI texts, voices, subtitles); ~~all game texts in language files, not in code~~ | Decision Tijmen 14-10-2026. ~~Language files keep translating possible later.~~ Struck 18-12-2026 (Tijmen): no language files until a translation is wanted; words live in the look files (`assets/config/*.ron`), not in code. |
| B9 | Language of code and documentation | **English**: code, comments, docs, commit messages, PRs | Decision Tijmen 14-10-2026. |
| B10 | Reference hardware | **Windows laptop with NVIDIA GTX 1650**, 1920×1080 | Decision Tijmen 14-10-2026, card corrected 15-10-2026 (the laptop has a GTX 1650, not a 1050). The fps requirements apply on this card; VRAM budget 2 GB kept (headroom below the 1650's 4 GB). |
| B11 | Original Red Alert audio (sound effects, voices and music) | **Optional, loaded at runtime from the player's own Red Alert files** (like OpenRA); never in the repo, a release or a CI artifact | Decision Tijmen 14-10-2026; music included by decision Tijmen 28-10-2026. EA released the code, not the media; the 2008 freeware download does not allow redistribution. Reading the player's own copy keeps the repo clean. Staalfront always works without it (CC0 sounds are the default; music falls back to the default music: CC0, or silence if there is none). See WP11.7 and WP11.4. |
| B12 | Cell size | **1 gameplay cell = 4 m**; maps 64×64 up to 256×256 cells (256 m up to 1,024 m). The visual terrain keeps its 1 m resolution (heightmap and materials per metre); gameplay data (terrain type, occupancy, pathfinding, building footprints, fog) is per 4 m cell. | Decided by the orchestrator on Tijmen's instruction, 17-10-2026. Vehicles are 4–8 m long and buildings 4.5–14 m (test pack v1 `manifest.json`), so a tank takes about one or two cells and a building 2×2 to 4×3 cells, the proportion RTS games are built on. At 1 m per cell a 256-cell map is only ~35 tanks wide and buildings take 20–154 cells; growing the map instead would multiply pathfinding and fog work by 16. The engine already handles a 1,024 m terrain (WP1.8 test on mirrored synthetic hills: 17 terrain draw calls at whole-map zoom). **Scale at the boundary:** sim positions are in cells (`Fx::ONE` = 1 cell); the presentation converts with one constant, 4 m per cell, at the sim→render boundary, and the terrain is 4 samples per cell side (done in WP1.14). Revisit only with a measured reason. |

---

## 1. Architecture

### 1.0 Technology choice

No Bevy or Fyrox: those are general-purpose engines. Bevy breaks its API every
quarter, schedules systems itself (hard for bit-exact determinism) and compiles
slowly; Fyrox brings a complete editor and scene graph that an RTS does not
need. An RTS is narrow by nature: one camera, one terrain, many identical
objects. Hence separate, stable building blocks:

| Component | Choice | Why |
|---|---|---|
| Window/input | `winit` | The standard, stable. |
| GPU | `wgpu` | Vulkan/DX12/Metal/WebGPU from one codebase; instancing for thousands of units. |
| Render math | `glam` | Fast, only in the presentation (sim uses fixed-point). |
| Simulation storage | **own struct-of-arrays with generation IDs** (no ECS framework) | Fixed, predictable order = determinism; cache-friendly; no magic. |
| Models | `gltf` | Open format, Blender export. |
| In-game UI | own, drawn with wgpu (sidebar, buttons, minimap) | Small and tight in style. |
| Editor/debug UI | `egui` (via `egui-wgpu`) | Quick to build, only for tools and debug panels. |
| Audio | `kira` | Mixing, positional, transitions for dynamic music. |
| Data | `serde` + `ron` | Readable game data. |
| Cartoon video fallback | deferred (WP12.4); when picked up: `rav1d` + a Matroska demuxer + libopus, benchmarked against VP9 on the reference laptop | Research 17-10-2026: an `ffmpeg` process means shipping an LGPL binary and installer work; no clip exists yet. |
| Tests | `proptest` (in `sf_math` and `sf_cutscene`) | Properties; regressions are pinned by checksums, golden PNGs and literals, not by a snapshot crate (`insta` was planned, no manifest lists it; removed 18-12-2026). |

### 1.1 Cargo workspace

```
staalfront/
├─ crates/
│  ├─ sf_math      fixed-point numbers, vectors, angles, deterministic RNG
│  ├─ sf_sim       the complete game simulation — no GPU, no I/O, no clock
│  ├─ sf_data      unit/building/weapon definitions (RON), validation, loading
│  ├─ sf_bridge    copies the sf_data definitions into the sf_sim tables (unit stats, terrain,
│  │               movement costs) at world creation; sf_sim and sf_data may not know each other
│  ├─ sf_ai        computer opponent: acts only via commands, reads only the fog-filtered observation
│  ├─ sf_engine    main loop, window, input, time, assets (no game rules)
│  ├─ sf_render    wgpu: terrain, models, camera, zoom, effects, LOD
│  ├─ sf_ui        own UI: widgets, text, minimap; later sidebar, selection, menus
│  ├─ sf_audio     sound, voices, music
│  ├─ sf_cutscene  cartoon player + script format
│  ├─ sf_net       lockstep network (later)
│  ├─ sf_thread_cpu  CPU time of the calling thread (Windows `GetThreadTimes`); the only crate allowed unsafe code
│  └─ sf_game      binary app: glues everything together
├─ tools/
│  ├─ sf_editor    map and mission editor
│  ├─ sf_headless  simulation without a screen: tests, balance, AI-vs-AI
│  ├─ sf_demo      engine demo and benchmark (phase 1)
│  ├─ sf_asset_check  checks delivered .glb models against the art brief (§10)
│  ├─ sf_icon_gen  writes the placeholder icons and cursors (assets/icons, assets/ui/cursors)
│  ├─ sf_ra_extract  turns the player's own Red Alert sounds into WAV (runs only on their machine)
│  ├─ sf_sound_gen  generates the CC0 fight sounds (assets/audio/sfx) deterministically
│  ├─ sf_music_gen  catalog and verifier for the own music tracks (assets/audio/music)
│  ├─ sf_voice_gen  filters the Piper renders into the unit voices (assets/audio/voice)
│  ├─ sf_model_gen  generates the vertex-colour GLB models of assets/set_v5
│  ├─ sf_look_preview  applies the colour grades of grade_look.ron to screenshots, writes contact sheets (WP11.11a-0)
│  ├─ sf_fx_gen    generates the effect textures of assets/fx (decal atlas, smoke and dust flipbooks; WP11.12f)
│  └─ sf_terrain_gen  generates the terrain splat tiles and the tuft atlas of assets/terrain (WP11.12r)
├─ assets/  docs/
```

**Hard rule:** `sf_sim` does not depend on `sf_render`. The simulation must be able
to run thousands of ticks per second in `sf_headless` without a GPU. That is
what lets agents test gameplay without a screen.

### 1.2 Simulation and presentation separated

- The simulation runs at 20 ticks/s with a fixed step. Input becomes a **command**
  (`Command`) that is executed on tick N — never a direct world mutation
  from the UI.
- Rendering runs at the screen refresh rate and **interpolates** between the previous and
  current tick.
- Every tick yields a **checksum** of the world state (for desync detection
  and regression tests).
- Game objects are entities in the struct-of-arrays storage (§1.0) with columns
  (position, owner, health, mission, movement, weapon…). Behavior per type via data, not via subclasses —
  that is the modern translation of the object hierarchy from the analysis (§3).

### 1.3 Coordinates

- Gameplay on a **cell grid of 4 m cells** (B12), maps 64×64 up to 256×256 cells
  (256 m up to 1,024 m); positions within a cell in fixed-point ("leptons", like the
  original). The visual terrain stays at 1 m resolution: 4×4 terrain samples per cell.
- Height is **visual only** plus a few gameplay effects (vision from a
  hill, slower uphill). No true 3D ballistics in v1.

---

## 2. Camera and seamless zooming (core requirement)

Goal: with the scroll wheel, smoothly go from **close-up on a single tank** to **the whole
map in view**, without jolts and without the controls breaking.

### 2.1 Camera
- Perspective camera with a fixed view direction (north up). Rotating with Q/E
  optional and off by default.
- Zoom = camera distance on a logarithmic scale (e.g. 12 m → enough to show the
  whole map). Scrolling zooms **toward the cursor** (the world position
  under the mouse stays under the mouse).
- **Angle follows zoom:** up close ~45° (cinematic, you see the sides
  of buildings), from afar toward ~80° (almost top-down, easy to read).
- Smooth damping, panning with edge scroll, WASD/arrow keys and
  middle mouse button drag. Pan speed scales with zoom.
- Double-click on minimap or space = go to last event.

### 2.2 What changes per zoom level
| Zoom | Units | Terrain | UI |
|---|---|---|---|
| Close-up | full models, animations, particles, shadows | full detail, decoration | health bars on selection |
| Middle (default play height) | full models, fewer particles | medium LOD | bars on damage |
| Far | simplified models (LOD) | coarse chunks | group bars |
| Strategic (the last 5 % of the zoom range, up to the whole map plus a full map size of margin) | **the same models, with strategic icons on top** (player color; triangle = vehicle, square = building, etc.), constant size on screen, fading in over the band | map-like display | area overlays, route arrows |

Models are drawn at every zoom; the icons are an overlay that fades in over the farthest band, not a replacement
for the models (see the note below).

*Note 08-11-2026 (decision Tijmen, after playing M1; `docs/rules/camera.md`): "I must be able to zoom out further,
and I keep seeing the buildings and the little soldiers." The farthest zoom now shows the whole map plus a quarter
map of margin on every side (`camera.far_margin`, `assets/config/camera.ron`). The model-to-icon swap of the first
version of this table is gone: models stay at every zoom (a modest, capped scale-up toward the far end keeps them
readable), and the strategic icons are drawn on top of them in the last ~15 % of the zoom range, fading in
(`zoom.icons_from`/`icons_full`). The click volume is the icon quad where the icon is mostly opaque, the model
elsewhere (section 2.3 is unchanged in that). All numbers are in RON.*

*Note 10-11-2026 (fix round 1 of the zoom PR, orchestrator decision following Tijmen's "follow your own
proposals"): the icons are drawn at most 60 % opaque (`zoom.icons_max_alpha`), so the model stays visible through
them at the farthest zoom; the switch of click volume, ring and bars and the effects follow the uncapped band
position. The click volume, the ring and the bars follow the drawn (scaled) model size instead of the true size.*

*Note 10-11-2026 (fix round 2 of the zoom PR; Tijmen after playing: "I want to zoom out much farther; they still
turn into icons far too soon"; orchestrator decision under his rule "your proposal holds if I do not answer"): the
farthest zoom shows the map plus a full map size of margin on every side (`camera.far_margin` 1.0); the icons come
only in the last 5 % of the zoom range (`zoom.icons_from` 0.95) and at most 40 % opaque (`icons_max_alpha` 0.4);
the models grow up to 2.5 times toward the far end (`model_scale_max`, 2.5 is the cap); the key K (`ToggleIcons`,
on by default) switches the icons off, models only at every zoom.*
*Fix round 3, same day: structures have their own far-zoom scale (`zoom.structure_scale_max` 1.6; units stay at 2.5),
because at 2.5 neighbouring structures overlapped by up to 13 m and a click could take the wrong one.*

### 2.3 Controls work at every zoom
- Selecting via ray → terrain + a click volume per entity; at
  strategic zoom the **icon quads** on the screen count.
- Drag selection works in screen space and thus at every zoom.
- Commands (move, attack) work unchanged even fully zoomed out.

### 2.4 Performance
- Terrain in chunks with LOD and frustum culling.
- Units via GPU instancing per model type.
- Goal: **60 fps with 1,000 units** in view, zoomed out, on the
  reference hardware (B10, GTX 1650); first measurement at the engine demo (phase 1, 5,000 units), final measurement in phase 16.

---

## 3. Phases

Every phase ends with something you can **play or see**. Work packages (WP)
are cut so that one agent finishes one in a single session. Acceptance is
always testable: a test, a headless scenario or a screenshot.

Engine first, then the game: phases 0 and 1 contain **no gameplay**. Only when
the engine demo (milestone M0) demonstrably runs does phase 2 begin.

### Phase 0 — Foundation
- WP0.1 Workspace with all crates (empty), `cargo fmt`/`clippy`/`test` green, GitHub Actions (Linux + Windows), lint that rejects `f32`/`f64` and `HashMap`/`HashSet` in `sf_sim`.
- WP0.2 **[xhigh]** `sf_math`: fixed-point type, vectors, angles (256 directions), deterministic RNG; property tests (proptest) and a test proving that the same sequence is bit-identical on Linux and Windows.
- WP0.3 `docs/`: architecture, conventions for agents (see §12), the analysis as source.
- WP0.9 Dev profile opt-level 1 (see §13). Merged to main 16-12-2026 (#235).
- WP0.10 Test tiers (`scripts/test-tiers.tsv`), the test picker (`scripts/pick_tests.py`, `--check` in CI lint), per-slot target dirs (`scripts/cargo-slot.sh`) and the merge gate (`docs/conventions.md` §10). On `join/look-v2` 18-12-2026 (#251).
- WP0.11 Build and CI speed (dev profile debug and dependency opt-level, CI cache key, `rust-lld` on Windows) and the local opt-in `SF_TEST_GPU=hardware`. On `join/look-v2` 18-12-2026 (#254, stacked).
- WP0.12 Shared test programs for sf_game, sf_render and sf_model_gen (`autotests = false`, one program per tier). On `join/look-v2` 18-12-2026 (#256, stacked).
- WP0.13 Join sync: main into `join/look-v2`, stale docs of round R1, the picker's root check. On `join/look-v2` 18-12-2026 (#265).
- WP0.14 Playable invariants as headless tests (shipped data). Merged via `join/look-v2` (#274, joined into main with #276).
- WP0.15 Three guards: clock and I/O patterns for `sf_sim` in the determinism script, every scenario in the CI list and `pinned.rs`, a licence line for every asset file. Planned (18-12-2026), no branch yet.
- WP0.109 Findings of the final reviews of `join/look-v2`: tests for the split hazed draw and the scan reach, bloom level and mask format checks, rule index. PR #286 to main open (22-12-2026). Open: the dust disc on slopes (A3, needs a design). Force fire inside the minimum range (B5) is WP5.7. Notes in `docs/progress.md`.
- WP0.114 Faster tests, in PRs A to F (build plan `docs/handover/2026-12-18/notes/buildplan-0.114-test-speed.md`). **A** (`wp/0.114-test-speed`): the CI test job cut in ten groups, `scripts/check_ci_groups.py`, `scripts/ci_times.py` and `pick_tests.py --budget`; no Rust. **B** (test fixtures: models loaded once, one renderer per setup) and **C** (renderer start order) follow. **E** (`wp/0.114e-runner-model-cache`, build plan `docs/handover/2026-12-18/notes/buildplan-0.114e-runner-model-cache.md`): the decoded models kept once per program (`glb::load_glb_file_cached`), so every runner after the first skips the decoding; a PNG that several models name is decoded once; the roster joins its model sets in one pass and shares the meshes.
- WP0.114f Shorter CI jobs (`wp/0.114f-ci-job-times`, build plan `docs/handover/2026-12-18/notes/buildplan-0.114f-ci-job-times.md`). Part 1 (steps 1 to 5; no Rust): own cache families for `render` and `model-gen`, `headless-save` cut in `save-economy` and `save-game`, the three release steps moved to the job `headless`, the sf_game `gpu` program as group `game-gpu`, `pins` cut by name in `model-gen-structures` and `model-gen`, a floor of passed tests behind every name filter. Part 2 (`wp/0.114f-2-ci-split`): the Windows `game-gpu` group cut by module in three, the runner hardware printed, step 6 (`save_economy` runs each scenario once). Step 7 (`terrain_readability` memo) follows apart.

**Done when:** CI green on two OSes; `sf_math` bit-identical on Linux and Windows.

_Note 08-12-2026 (decision Tijmen, CI layout): a pull request runs the lint and the workspace tests on Linux only, split over five parallel test groups (`ci.yml` job `test`); a push to a join (`join/**`) or to main runs them on Linux and Windows; the headless scenarios and the Linux/Windows checksum comparison run on both systems for every pull request. Reason: a PR waited 1.5–3 hours for the serial `cargo test --workspace` (about 74 min on Linux, 96 min on Windows for PR #190). A Windows-only failure in the workspace tests now shows on main after the merge and is fixed in the next night._

_Note 22-12-2026 (WP0.114): the job `test` has ten groups now instead of five (`docs/conventions.md` §10, "CI groups"); which system runs when is unchanged._

### Phase 1 — Engine
A thin, own engine (§1.0) with everything the game will need later, tested
with placeholders. Engine crates know no game rules: no "tank", no
"ore", only meshes, instances, entities, commands and checksums.

*Core*
- WP1.1 `sf_engine` — main loop and input: winit window (windowed/fullscreen, DPI scaling), loop with fixed sim tick (20 Hz) and rendering at screen refresh rate with an interpolation factor, input layer (keys/mouse/wheel → actions, mapping in RON), frame time measurement, asset paths and hot-reload of RON in debug.
- WP1.2 **[xhigh]** `sf_sim` core: world as struct-of-arrays with generation IDs, fixed tick, `Command` queue on tick N, checksum per tick. One placeholder behavior "wander" (fixed-point, deterministic RNG) so thousands of entities move without gameplay.
- WP1.3 **[xhigh]** `sf_headless`: runs N ticks of a scenario file, writes checksums and a JSON log; CI compares the checksums of Linux and Windows (10,000 ticks, 5,000 wanderers).

*Presentation*
- WP1.4 `sf_render` basics: wgpu device and surface, depth buffer, one directional light + ambient light, WGSL shaders with hot-reload in debug, offscreen rendering to PNG for screenshot tests (Linux: Mesa lavapipe; Windows: DX12 WARP).
- WP1.5 Camera per §2.1: logarithmic zoom from 12 m to the whole map, zoom to the cursor, angle follows (~45° → ~80°), damping, panning (edge scroll, WASD/arrow keys, middle mouse button), pan speed scales. Unit test: the world point under the cursor stays within 1 cm at every zoom step.
- WP1.6 Instancing: one instance buffer per mesh, positions interpolated per frame from two sim ticks, placeholder primitives (cube, cylinder, cone) in player color, CPU frustum culling per map tile. Stress test: 10,000 instances.
- WP1.7 Terrain: engine map format (RON + heightmap, material index per 1 m terrain sample), mesh in chunks of 32×32 samples, procedural materials via a texture array.
- WP1.8 **[xhigh]** Terrain LOD and culling: LOD levels per chunk based on screen error, seams closed (skirts or stitching), frustum culling; zoomed out on a 256×256-sample terrain ≤ 300 draw calls (also checked on 1,024×1,024 samples, the B12 maximum).
- WP1.9 **[xhigh]** Model LOD and strategic icons: LOD chain per model, and at strategic zoom screen-fixed icons (shape + player color) with crossfade (§2.2); click volume per zoom (ray on model, icon quad on screen).
- WP1.10 glTF models: loading of mesh, base-color material and node hierarchy (turret separate from hull), rigid node animation; hooking into instancing and model LOD. Skinned animation deliberately not yet. Axis and unit conversion happens once, in the loader: glTF (right-handed, Y up) is converted to the engine convention, which this WP fixes in `docs/conventions.md` (proposal: metres, Y up, front +X, ground at Y=0). The conversion is applied to vertices, normals, node matrices and rotations; the renderer and shaders never correct axes. A test model with a known orientation must prove front, up and handedness. The loader also merges a part's per-material nodes into one mesh (one draw per part per LOD) and strips `_LOD*` suffixes from part names (`assets/testpack_v1`). (Idea borrowed from BRUTAL's `GltfLoader.Transform.cs`; no code taken, licence not compatible.)

*Interface and sound*
- WP1.11 Debug panels with `egui` (via `egui-wgpu`), toggled with F1: frame time graph, draw calls and instances, camera settings adjustable live, sim tick and checksum, LOD coloring, cell grid overlay.
- WP1.12 `sf_ui` — own UI on wgpu: rectangles, nine-slice, text (glyph atlas), buttons, panels with anchors, UI scale, input that the UI receives first; minimap (render to texture, click = move camera, frame of the field of view).
- WP1.13 `sf_audio` with `kira`: sound bank in RON, positional sound relative to the camera (volume and panning, quieter when zooming out), music with crossfade; without an audio device (CI) run on silently instead of crashing. One CC0 test sound with a license line.

*Demo*
- WP1.14 `sf_demo` — the engine demo: generated 256×256-cell map (1,024 m, B12) with relief; introduces the one sim→render scale constant (4 m per cell) and a terrain of 4 samples per cell side, replacing the current cell = metre assumption in `sf_game` (map size passed to the sim, `render_bridge`, instancing, debug-UI grid labels); 5,000 wandering placeholder units (3 mesh kinds, 4 player colors, a few glTF test models), minimap, egui panels, sound on clicks. Benchmark mode `--bench`: fixed camera flight from close-up to full overview and back, writes frame times (p50/p95/p99) and the sim checksum to JSON. In CI: runs on lavapipe/WARP as a smoke test with screenshots at three zoom levels (no fps requirement, that hardware is software).
- WP1.17 `look-hot-reload` — debug-only hot-reload of look files (`docs/rules/hot_reload.md`): 300 ms debounce in `sf_engine`, `EngineConfig.hot_reload` gated off under `--shots`/`--bench`, one route table in `sf_game::look_reload` covering all 22 `*_look.ron` files (10 reload + 12 restart needed with reasons), dust-only `effects.ron` reload, pins the `scene.wgsl` shader poll with a test and stops it under `--shots` and `--bench`.
- WP1.18 `gizmos` — world-space debug gizmo lines (`docs/rules/debug_gizmos.md`): six F1 panel toggles, all off by default (weapon range, body radius, footprints, haze islands, sun fit, terrain tiles), drawn last in the scene pass through a new `DrawGroup::Gizmos`, depth tested against the real depth, the haze mask left untouched, numbers and colours in the new `debug_look.ron` (hot-reloaded, the 23rd look file and 11th reload route, shared with 1.19's `timing` block). With every toggle off the picture is bit-identical to before this package.

**Order and parallelism:** WP1.1 and WP1.2 first (parallel). Then three tracks
side by side: *sim* (1.3), *presentation* (1.4 → 1.5 → 1.6 → 1.7 → 1.8 →
1.9 → 1.10) and *interface* (1.11, 1.12, 1.13, as soon as 1.4 exists). WP1.14 as
the last.

**Done when (milestone M0 — engine demo):**
- `sf_demo --bench` achieves on the reference laptop (GTX 1650, 1920×1080) **p99 frame time ≤ 16.7 ms (≥ 60 fps)** over the entire camera flight with 5,000 units in view, from close-up to the whole map;
- smooth zooming to the cursor without jolts, judged by Tijmen on the laptop;
- headless: 10,000 ticks with 5,000 wanderers, checksum equal on Linux and Windows;
- CI green on two OSes, including screenshot tests;
- egui panels show frame time, draw calls and checksum live.

### Phase 2 — Playfield
The first gameplay work: the map gets meaning for the game.
- WP2.1 Map format (RON) extended with terrain type per cell (grass, road, water, rock, ore, bridge) in `sf_data`; `sf_sim` knows terrain type and occupancy per cell.
- WP2.2 Materials per terrain type in the presentation (on the engine terrain of WP1.7).
- WP2.3 Minimap shows terrain types (on the minimap of WP1.12).
- WP2.4 Cell grid overlay colors by terrain type and occupancy.

**Done when:** a 256×256-cell (1,024 m) playfield loads in sim and presentation; headless test checks terrain types and occupancy per cell.

**Laptop benchmark M0b (decision Tijmen 22-10-2026):** after WP2.4 Tijmen runs `cargo run --release -p sf_demo -- --bench` again on the reference laptop (GTX 1650, 1920×1080); the p99 frame time must stay ≤ 16.7 ms with the terrain materials, minimap and overlay in. Baseline: M0, p99 3.9 ms (`docs/bench/m0-2026-10-22.json`). Met: no run was made right after WP2.4; the plain run of 28-10-2026 (same scene, later main, p99 3.993 ms, `docs/bench/plain-2026-10-28.json`) counts as M0b (decision Tijmen 31-10-2026).

### Phase 3 — Units, selection and commands
- WP3.1 `sf_data`: unit definitions (speed, turn rate, movement class, health, armor, weapons, cost, model).
- WP3.2 Units spawn in the sim from `sf_data` definitions; presentation via the engine (instancing, interpolation, LOD from phase 1).
- WP3.3 Selection: click, drag, shift-add, double-click = all of this type in view, groups Ctrl+1–9.
- WP3.4 Commands as state (analysis §5): stand still, move, attack, attack-move, guard, stop, scatter. Queue with shift.
- WP3.5 Cursor context: the cursor shows which command a click gives.
- WP3.6 Icons per unit type and faction on the icon system of WP1.9.

**Done when:** you select and move units at any zoom; commands are sim commands and thus reproducible in headless.

### Phase 4 — Movement and routes
- WP4.1 Movement classes (tracked, wheeled, foot, hover, water, air) with terrain costs.
- WP4.2 **[xhigh]** Hierarchical A* (sectors/portals) for single units.
- WP4.2b A route search always ends: a leg over a border is cut at its last entry into the far sector (`docs/rules/pathfinding.md`).
- WP4.3 **[xhigh]** Flowfields for groups toward one goal.
- WP4.4 **[xhigh]** Local avoidance and collisions (units push, wait, detour); stuck unit to a free neighbor cell (analysis §6).
- WP4.5 Turn before driving for vehicles, turrets turn separately from the hull.
- WP4.4b **[xhigh]** Robust group arrival (follow-up of the WP4.5 review): the "done when" below holds for every wheeled turning radius from 1.25 to 2.0 cells, not by chance; the shipped radius becomes a realistic 1.5.
- WP4.6 Formations (group keeps shape, slowest sets the pace).
- WP4.7 Replan on blocked route or disappeared target; destination ≠ route.

**Done when:** 200 units cross a bridge in a headless scenario: all arrive, none stuck; ≤ 1 % end further from the goal than 1.3× the radius of a disc whose area is the sum of the units' spacing² (bodies on a square lattice); no two bodies overlap by more than ¼ cell during the run or 1/16 cell at the end.

_Note: this replaces "≤ 1 % outside 5 cells (20 m)" by the orchestrator decision of 18-10-2026, because bodies make 5 cells physically impossible (the packing radius for `bridge_200` is 7.37 cells)._

### Phase 5 — Combat
- WP5.1 Weapons and bullet types as data: range, reload time, damage, damage type, projectile type.
- WP5.2 Projectiles as separate entities: straight, arcing, guided, falling (analysis §8), with fuse/detonation.
- WP5.3 Armor table: damage × armor type → percentage; splash damage with falloff.
- WP5.4 Target selection and automatic return fire, priorities, range check.
- WP5.5 Destruction: free up cells, wrecks/rubble, effects.
- WP5.6a Visual effects, part one: an effects event queue (lossless, sim thread to picture), a particle pool and one instanced pipeline, `assets/config/effects.ron` (muzzle flash, impact, explosions, smoke by damage type and weapon id), zoom behaviour (pixel clamp, fade with the icon cross-fade, fewer particles at middle zoom, a death flash kept at strategic zoom) and projectile tracers. Presentation only: `sf_sim` is not touched.
- WP5.6b Visual effects, part two: muzzle and fx anchors in the glb loader (the flash starts at the model's muzzle node) and `sf_demo --bench --fight` (the combat scene for the M0c benchmark).
- WP5.7 Force fire at a point or prop inside the minimum range of the first weapon: the unit steps back until it can fire (owner's decision 22-12-2026). Rule in `docs/rules/props.md`, "Step back".

_Note 27-10-2026: WP5.6 ("visual effects: muzzle flash, impact, explosions, smoke (particles), scale with zoom") is split into WP5.6a and WP5.6b. Decided by the orchestrator with Tijmen's approval. Part one needs nothing from the model loader and can be built and tested on the finished combat; part two needs the loader and the benchmark scene. The M0c benchmark (below) runs after WP5.6b._

**Done when:** headless "10 tanks vs 20 infantry" gives the same outcome and checksum every run; it looks that way in the game too.

**Laptop benchmark M0c (decision Tijmen 22-10-2026):** after WP5.6b (was: after WP5.6) the same laptop run again, with combat and effects in the demo scene; p99 frame time ≤ 16.7 ms and `sim.tick_ms` p99 well within the 50 ms tick, compared with M0 and M0b. Met 28-10-2026: p99 4.42 and 4.35 ms, `sim.tick_ms` p99 3.2 ms, compared with M0 and with the plain run of the same day that counts as M0b (`docs/bench/README.md`, "M0b and M0c result").

### Phase 6 — Buildings, building and power
- WP6.1 Building definitions: footprint, build time, power, requirements (tech tree), function.
- WP6.2 Placement: validity (terrain, proximity to own base), ghost preview under the cursor.
- WP6.3 Build animation tied to state — animation before mission logic (analysis §10).
- WP6.4 Power: generation/consumption, shortage slows production and switches off defenses; damage lowers generation.
- WP6.5 Production: queues per factory type, progress, exit + free spot, rally point.
- WP6.6 Repair and sell as processes with progress.
- WP6.7 Defensive buildings with turrets.
- WP6.8 Damage display: damaged and heavily damaged model, smoke, fire.
- WP6.9 Controls for production buildings: a rally point by right-click and a sidebar tab that follows the selected factory (UI only, no `sf_sim` change).
- WP6.10 Repeat toggle ("herhaalknop") per factory: a finished item goes to the back of the queue (sim: a command, hashed state; no existing scenario is re-pinned, the flag hashes only while it is on, one new scenario `production_repeat`).
- WP6.12 Cancel a structure under construction (decision Tijmen 18-12-2026): a new command `CancelStructure`, entered in Sell mode by a click on the scaffold, refunds in full what was paid so far; placement stays accepted without money. Planned, no branch yet.

_Note 11-11-2026 (WP6.10, decision Tijmen 10-11-2026, details by the orchestrator under his rule that his proposal holds if he does not answer): a per-factory repeat toggle, default off. With repeat on, a finished unit goes back at the end of that factory's queue at zero progress, through the checks of a new `QueueUnit` (requirements, queue limit, which stays 5: the finished item leaves before its copy goes in). Money has no new rule: items pay per tick and wait in `WaitingForMoney`; repeat does not switch itself off without money. The free harvester is never repeated; a cancelled item does not come back; turning repeat off lets the queue run out. `SetRepeat { factory, on }` (tag 18) is refused for anything that is not the sender's own standing factory (refusals of `SetRally`, no new kind); `repeat` is hashed with the rally point of each factory. UI: a loop button in the sidebar row next to repair/sell, for the primary factory of the open tab and lit when on; a repeating factory shows a small loop sign on its queue item. No key._

_Note 13-11-2026 (WP9.1e, orchestrator): `hp_per_tick` is 1 now, not 3 (see the Phase 9 note and `docs/rules/repair_sell.md`, "The rate and the wave"): repair of a structure without a price (the construction centre) is free, and at 3 it out-healed up to five idle light tanks (six took 6,052 ticks; a best-case fixture). A repair of a priced structure costs the same as before; it takes three times as long._

_Note 10-11-2026 (Tijmen after playing M1: "ik mis dat je een gebouw aanklikt en dat je een marker neer kunt zetten waar ze heen moeten als ze gebouwd zijn" and "als ik barak kies kan ik ook gelijk menu voor de soldaten"; the decisions below are the orchestrator's, under Tijmen's rule that his proposal holds if he does not answer): **WP6.9** is UI only and uses the existing sim command `SetRally`. (1) With own standing factories selected, a right-click on the map sends `SetRally { cell: Some(cell) }` for each of them; a right-click on one of the selected factories sends `cell: None` (clear); the cursor shows a rally cursor over the ground (and a struck-through flag over the factory), a cell in shroud is allowed like a move order, off the map gives no command. (2) A mixed selection: the units get their normal order and the factories rally to the same cell (as in StarCraft II); a right-click on an enemy makes the units attack and the factories set nothing; a right-click on a selected own factory makes the units guard it and leaves its rally point alone (a clear is only done with factories alone selected; review of PR #116, 11-11-2026). (3) The rally flag stays; a line from the factory's exit cell to the flag is drawn only while that factory is selected, its colour and width in `production_look.ron`; own flags are always shown. (4) When the selection changes and holds an own factory, the sidebar shows that factory's tab (the first one in the stable selection order, which is also its primary); only on a change of the selection, never every frame, so a tab picked by hand stays; units only leave the tab as it is. (5) The debug key G stays. (6) A rally right-click raises no unit voice; with a mixed selection the units' order voice plays as for a plain order. **WP6.10** (repeat) follows, decided by Tijmen on 10-11-2026: a "herhaalknop" per factory (a repeat toggle, not a longer queue); it needs a sim command and re-pins, so it is a separate work package._

_Note 31-10-2026: WP6.5 (production) is built before WP6.4 (power), decided by the orchestrator. Milestone M1 ("build a base, harvest, make units, attack, win") needs units to be made and does not need power. WP6.4 later hooks into production through a speed factor that WP6.5 leaves as a documented hook, fixed at 1 (`docs/rules/production.md`)._

### Phase 7 — Economy
- WP7.1 Ore on the map: fields, amount, slow regrowth.
- WP7.2 Harvester: search, harvest, drive back, check in at refinery via **messages** (analysis §11, §13), unload, repeat.
- WP7.3 Storage capacity, fill level visible: a storage capacity per building in the building data (the refinery has one), the player's stored ore capped by the capacity of its standing buildings, a fill bar on the refinery and a stored / capacity readout.
- WP7.3b The silo as a building (a structure whose job is storage), after the tech tree in `docs/rules/buildings.md` is approved.
- WP7.4 Money in the UI, deducting costs during production.
- WP7.5 Refinery choice and queues: a harvester picks the refinery by expected wait (queue length plus travel), not by straight-line distance alone; queued harvesters wait clear of the approach, so many harvesters keep delivering.
- WP7.6 The M1 match: one small map with two bases, a static opponent and a fixed win and loss rule in the sim, so that M1 can be played: a match file (`assets/matches/m1.ron`: map, players, credits, starting objects), a defeat and win rule in `sf_sim` (a player is defeated when it owns no standing structure and no armed unit; the last one left wins; its own checksum section, only in a world with match rules), a result banner ("Victory" / "Defeat") and `sf_game --match`; the pinned headless scenario `match`.

_Note 27-10-2026: WP7.5 added by the orchestrator after the WP7.2 review measured that throughput collapses with many harvesters (6 harvesters deliver 3200 ore in 4000 ticks, 48 deliver 618): the straight-line choice sends every harvester to the same bay and the queue blocks its approach. WP7.2 records it as a gap; WP7.5 touches `sf_sim` and comes after WP7.3 and WP7.4._

_Note 28-10-2026: WP7.3 ("storage capacity and silos, fill level visible") is split into WP7.3 and WP7.3b. Decided by the orchestrator (Tijmen delegated WP splits to the orchestrator on 27-10-2026). The silo is a new structure role: the campaign uses none (`content/production.md`) and the tech tree in `docs/rules/buildings.md` still waits on Tijmen's approval. WP7.3 builds the storage mechanism and a storage capacity per building in the data, so a silo later is a record in `unit_defs.ron` with a `storage` number; WP7.3b adds that silo once the tech tree is approved._

_Note 01-11-2026: WP7.6 added by the orchestrator. PLAN.md put M1 at the end of phase 7, but no work package built the map, the opponent or the win condition. The full scenario format with triggers is phase 10 (WP10.1 to WP10.3) and M1 does not need triggers, so WP7.6 builds only the minimum: a match map file, a fixed win and loss rule in the sim and a static opponent (no AI before phase 9). WP10.1 later absorbs the match file into the scenario format. WP7.6 is built after WP6.5 and stacked on it (sf_sim work packages are built one after another, section 12.3); see `docs/rules/match.md`._

**Milestone M1 — vertical slice (end of phase 7):** one skirmish map, you against
a static opponent: build a base, harvest, make units, attack,
win. First moment to really play and adjust the design.

*08-11-2026 (Tijmen): **M1 reached.** Tijmen played the M1 match on the reference laptop (GTX 1650) with the original
Red Alert audio on (`--ra-audio`) and won; "went well". Decisions from that play:*
- *Loss rule: a player is defeated when it has **lost its construction center** (no standing `construction_center`),
  instead of "no standing structure and no armed unit" (hunting the last unit was tedious). Built in **WP7.7**.*
- *`acquire_needs_sight` (WP8.2a) goes **on** in the M1 match and as the default of the vision rules. Built in **WP7.7**
  together with the loss rule, because both move the pinned `match` scenario.*
- *The WP3.3 selection decisions (PR #44) are **confirmed** as built.*
- *Unit voices on select, move and attack were missed: **WP11.2 is next**, before phase 9.*

*08-11-2026 (Tijmen, after playing M1; and the orchestrator under his rule "your proposal holds if I do not answer"; built in **WP6.11**): (1) everything is built **1.5 times faster**, structures and units: one exact fraction `build_speed: (num: 3, den: 2)` in `assets/config/production.ron`, build ticks rounded up, the price still paid exactly (`docs/rules/production.md`, "Build speed"). (2) The sandbox demo base (`--harvest`) gets enough power plants that it makes at least what it uses (it stood at 270 used of 100 made). (3) The ore silo's place in the tree, **requires refinery**, was approved on 08-11-2026 (WP7.3b follow-up): the sandbox now places it.*

*11-11-2026 (orchestrator, follow-up of #115; the date of the note above is corrected: Tijmen decided on 08-11-2026, PR #115 review point 5): his decision was "everything builds 1.5 times faster", so the **plain sandbox** (no `--harvest`, no production rules) builds at 3 / 2 as well. The proposal holds unless Tijmen says otherwise: the game scales the sandbox's building table by the `build_speed` of `production.ron` (`playfield::with_sandbox_buildings`), the sim is untouched, and the sidebar shows the same scaled ticks (`docs/rules/production.md`, "Build speed"). The headless scenarios without a `production` block keep the data's ticks.*

**Queue for the orchestrator (set 08-11-2026), in this order:**
1. **WP7.7** The loss rule and sight-gated targeting from the M1 play, in `sf_sim`: (a) a player is defeated when it owns no standing `construction_center`; the last player left wins; a player that never had one in its match file is a match-file error, checked when the file loads (`sf_data::match_def`); (b) add a `construction_center` to the opponent in `assets/matches/m1.ron` (it has none today), placed so the base still makes sense; (c) `acquire_needs_sight` on by default and in `m1`; (d) re-pin `match.expected` and update `tools/sf_headless/tests/match_m1.rs`, with the change of the winning tick explained in the PR; (e) `docs/rules/match.md` and `docs/rules/vision.md` follow. The old rule stays nowhere (no flag). Checksum section unchanged in layout.
*08-11-2026 (orchestrator, with Tijmen: "follow your own proposals"; built in WP7.7): the #105 measurement showed that with the gate on a unit whose sight equals its weapon reach loses targets at the limit of its reach (the rocket trooper, sight 5 and reach 5, did not pick a tower at squared distance 26). Decision: **the visibility test for target acquisition is measured to the target's edge, like the reach** (a structure: any footprint cell or a visible cell beside it; a unit: its own cell or a neighbour cell its body reaches), in integers, before the gate goes on, so M1 does not get that regression. Rules: `docs/rules/vision.md`, "Measured to the edge".*

2. **WP11.2** *(built 09-11-2026, PR in review; `docs/rules/voices.md`)* Voice responses (see Phase 11), built now: `sf_game` raises `unit.select`, `unit.move` and `unit.attack` (the bank events, mapped to Red Alert voices in `assets/audio/ra_mapping.ron`) on the player's own selection and orders, from the UI side (no sim event needed: these are the player's own actions), with a brake against spam (one voice at a time, a minimum gap, not on every box-select frame). Without the Red Alert files the events stay silent unless the bank has a CC0 sound. Test: the brake and which event each action raises, headless where the runner allows.
3. ~~**WP1.16 Stutter in play**~~ **Closed 11-11-2026** (see the note at the end of this item) *(10-11-2026, orchestrator, with Tijmen: "make a plan to fix it and put it on GitHub",
   after an M1 play on the laptop that stuttered; evidence in `docs/progress.md` follow-up 35: frames of 0.6 to 1.6 s
   with vsync on, 125 late snapshots)*. Built **before phase 9**. Measure first, then fix only what the measurement
   shows; no fix on a guess.
   - (a) **A hitch log in ordinary play**, not only in `--bench`: every frame over 50 ms writes one line with its parts.
     The runner times some of them today (snapshot convert, build+cull, instance upload with the buffer allocations,
     `render_ms`, which includes present). **New in this WP:** the event-loop gap before the frame (the time the
     main thread was not in the frame callback), surface acquire and present measured apart from the rest of
     `render_ms`, and the CPU time of the main thread in that frame. `std` has no thread CPU time, so on Windows it comes
     from `GetThreadTimes`, through a direct `windows-sys` dependency with the feature
     `Win32_System_Threading`, for Windows only. *(11-11-2026, WP1.16a as built: that dependency sits in the
     new crate `crates/sf_thread_cpu`, not in `sf_game`, because the workspace forbids unsafe code; the crate
     has `unsafe_code = "deny"` and one function with `#[allow(unsafe_code)]` and a SAFETY comment, every
     other crate keeps the workspace's `forbid`. `sf_game` now also has a normal dependency on `sf_headless`
     for the record format.)* That crate is already in `Cargo.lock` as a transitive dependency, and it
     is motivated here because suspect 5 needs to tell a thread that was not running from one that was busy. On other
     platforms the field reads "not measured". Plus what happened in the frame: window events (resize, move, focus,
     occlusion), a music track start or decode result with its time, the number of sound starts, and the tick number of
     a sim tick over 20 ms. The hitch log and the play's exit summary also report the **total number of frames and the
     number over `sf_game::bench::HITCH_MS`** (25 ms), as the benchmark does, so the done-when below can be read from
     the run. Also `--hitch-log FILE` (JSON), so Tijmen's next play hands back a file. Cost when nothing is slow: one
     comparison per frame.
   - (b) **The sim side, without breaking `sf_sim`'s rules.** The clock stays out of `sf_sim`: the sim thread in
     `sf_game` already times each tick and logs a tick over 20 ms with its number. A split per system is made on a
     **headless replay** with a sampling profiler (no code in `sf_sim`). A timing hook inside `sf_sim` is not part of
     this WP; if one turns out to be needed, it is Tijmen's decision (section 12.4). No checksum, pin or `.expected`
     moves. The replay comes from a **command record**, `sf_game --match --record FILE`:
     - The file is an `sf_headless` scenario. That format already has `match_file` and commands at later ticks
       (`tools/sf_headless/src/scenario.rs`).
     - Each command is written on the sim-thread side with the tick it **actually ran at** and its exact fixed-point
       values.
     - Every command the game can send is covered, or the WP adds it to the scenario format.
     - A test plays a recorded match to its end in the game's sim thread and in `sf_headless` and gets the **same
       checksum at every tick**.
   - (c) **Suspects to rule in or out, each with its own measurement:**
     1. **Instance buffers.** They grow during play, because `reserve_units` runs only at start and on a scene swap.
        This is likely only a few allocations (follow-up 35).
     2. **The music.** The allocation, the decode and the 16-bit copy already run on the decode thread. The main
        thread does the hand-over (`inject`, `play_music`) and frees the old track, about 50 MiB. Measure those against
        the 0.12 ms main-thread figure in `docs/rules/audio.md`, with a forced track switch every 10 s in a test scene,
        and say why one decode took 804 ms instead of about 40.
     3. **Windows window handling.** Resizing and moving the window block the event loop.
     4. **The sim thread** in M1 with many units (fog of war, targeting with sight): the 62 ms tick and the late
        snapshots.
     5. **The machine itself.** A long frame with little main-thread CPU time means the thread was not running
        (another program, antivirus). In the 1,628 ms and 885 ms frames the sim kept its pace, so only the main thread
        stood still; that counts against suspects 4 and 5 for those frames.
   - (d) **Fix** what (a) to (c) show, each with a test that fails without it where the runner allows one, and a
     measured before/after in the PR.
   - **Done when:** in a 10-minute M1 play on the GTX 1650 laptop with vsync on and `--hitch-log`:
     - no frame is over 50 ms, except during a window resize or move;
     - fewer than 0.1 % of the frames are over 25 ms (the benchmark's hitch threshold, `sf_game::bench::HITCH_MS`);
     - late snapshots are 0, or each one is explained.

     And Tijmen does not feel it stutter. A p99 frame time is not the criterion with vsync on, because a quiet second
     already sits at about 17 ms. The laptop play is Tijmen's; the PR gives him the command.
   *10-11-2026 (orchestrator): **WP1.16 is split.** **WP1.16a** builds the measuring half: (a) the hitch log with `--hitch-log`, (b) the
   command record with `--record` and its replay test, and from (c) the suspects that can be measured in the container (1, 2, 4) with the
   fixes that a measurement proves; it also records the swap-chain acquire outcome and the `on_resize` time, and reuses the minimap texture
   (confirmed waste). **WP1.16b** fixes what Tijmen's hitch-log file from the laptop shows (suspects 3 and 5 and anything new). Rules:
   `docs/rules/hitch_log.md`.*
   *11-11-2026 (Tijmen's laptop run with the hitch log, main `a0acd79`): **the stutter did not come back in a play of 5 min 44 s**
   (2 frames over 50 ms: frame 1 and the window maximise; 0.039 % over 25 ms; 0 late snapshots; Tijmen felt none). The play
   stopped at tick 6887, before the part of the match in which the worst frames of 10-11 fell (ticks 7476 to 8003). The log gives
   **WP1.16b nothing to fix**. The cause of 10-11 is not proven; two candidates are the minimap texture reuse of WP1.16a and the
   reviewer agent that ran the full gate on the laptop during that play. The done-when is not met as written: frame 1 (69.3 ms)
   is over 50 ms without a resize, and the play was shorter than 10 minutes. Proposal for Tijmen to decide: the done-when counts
   frames after the first 90, as the hitch log does. Open: one 10-minute play to close the WP. Numbers and files:
   `docs/progress.md` follow-up 35.*
   ***Closed 11-11-2026 (Tijmen: "Sluit WP1.16" to the orchestrator; confirmed in chat the same day: "Yes, close it").** WP1.16
   is closed on this run and on Tijmen not feeling any stutter; the 10-minute play is not required and WP1.16b is not built.
   Tijmen was asked about the two proposals in chat on 11-11 and did not answer them, so the orchestrator applies his rule "your
   proposal holds if I do not answer": no agent builds or tests on the laptop during a measured play, and this run is read after
   its first 90 frames. A warm-up rule for later measured plays is not decided here. If stutter comes back, the hitch log and the
   record are the first step.*
4. Then phase 9 (computer opponent) as planned.
   *10-11-2026 (Tijmen: "fase 9 mag eerder beginnen"): phase 9 starts before WP1.16 is fully done; WP1.16b waits for Tijmen's laptop log
   and does not block it. The AI parts edit `ci.yml` and `pinned.rs`, so they are built in sequence with the `sf_sim` work packages:
   WP6.11 (build speed), then WP9.1a, then WP6.10 (repeat toggle), then WP9.1b, then WP9.1c and WP9.1d.*

### Phase 8 — Vision
- WP8.1 Shroud (never seen) and fog of war (seen, not current) per player, cell-based in the sim.
- WP8.2 Vision range per unit, height bonus.
- WP8.3 Presentation: soft edges, last-seen buildings as a "ghost".
- WP8.4 Minimap and strategic icons respect vision. Icons are drawn last and without depth, so a fog layer cannot hide them: unseen units must be removed from the icon list on the CPU (see `sf_render::icons`).

*05-11-2026 (orchestrator, with WP8.1): WP8.2 is split. **WP8.2a** is the targeting gate (auto-acquisition only of cells the owner sees, retaliation always allowed), the sight rules of structures and the allied-vision hook, on top of `World::visibility` that WP8.1 builds; **WP8.2b** is the height bonus and waits until the sim has integer height levels and a map with relief exists (both maps are flat and the sim has no elevation today). WP8.1 computes what each player sees and changes no behaviour (`docs/rules/vision.md`).*

*06-11-2026 (orchestrator, WP8.2a): the targeting gate is **behind a flag in the vision rules (`acquire_needs_sight`), off by default and off in the M1 match** until Tijmen has played M1 and decides; WP8.2a measures what turning it on would change in `match` (won at tick 8067 instead of 5967, 8 units lost instead of 6) and does not ship it on. The headless `match` scenario has the same vision rules as `sf_game --match` (review finding 1 of #104), `match.expected` re-pinned for that. Shared (allied) vision is a per-player list in the rules, empty by default; no diplomacy system.*
*07-11-2026 (orchestrator, with WP8.3): **WP8.3 and WP8.4 are built together in one PR.** Both read the same snapshot fields from WP8.1 (`fog_version`, the two bitsets, `seen` per view) and neither touches the sim, so they share one presentation layer: the soft shroud and fog on the terrain, ghosts of structures last seen, and everything an unseen object of the other side is removed from on the CPU (models, the icon list, picking, the cursor, bars, effects, wrecks, tracers, the minimap). WP8.2a (vision-gated targeting, in the sim) is built in parallel on its own branch; this PR stays out of `crates/sf_sim/` and moves no pin (`docs/rules/fog_look.md`).*

### Phase 9 — Computer opponent
Layered (analysis §12, §22G):
- WP9.1 **[xhigh]** Strategic: build order, economy, tech choice, attack timing.
  *10-11-2026 (orchestrator, design memo `wp9.1-ai-ontwerp`; Tijmen: "fase 9 mag eerder beginnen"): WP9.1 is built in four parts, none of which
  touches `crates/sf_sim/`. **9.1a** the frame (built): `sf_ai` with the observation fence, the last-seen memory, the state and its digest, the
  think schedule; `sf_data::ai_profile` and `assets/ai/normal.ron`; the `ai` field and the driver in `sf_headless`; the scenario `ai_fog`;
  the lints. The AI observes and sends no command. **9.1b** [xhigh] base and economy (goal list, placement, power, harvesters, silo, repair,
  rebuild; scenario `ai_base`). **9.1c** army and timing (production mix, scouting, minimal operations, attack timing, defence;
  `ai_vs_passive`; the rules in `docs/rules/ai.md`). **9.1d** the game hookup (`controller` field in the match file, the sim thread calls
  the driver). Architecture rule 2 now reads "acts only via commands and reads only through the fog-filtered observation".*
  *12-11-2026 (orchestrator; the open choices of the WP9.1b design memo of 11-11-2026, which Tijmen did not answer, so the
  recommendations hold): 9.1b is split in **9.1b-1** (observation additions and the fenced `Lens`, the budget, the goal list, the power
  rule, placement, the construction manager; scenarios `ai_base`, `ai_noore`, `ai_boxed`) and **9.1b-2** (the economy manager:
  harvesters, silo, repair; `ai_economy`, `ai_rebuild`). Decisions: (1) the full price is saved before a normal build starts; emergencies
  (no refinery, a power shortage) start unfunded; (2) ore field locations are map knowledge (terrain), amounts only when seen; (3) the AI
  builds only on ground it sees now (`Lens::placement` answers only for a fully visible footprint and exit); (4) `placement_cap` 256 until
  measured, 32 if the worst think exceeds 1 ms: measured with 5,000 entities, a think whose every question fails takes 2.4 to 4.9 ms
  at 256 and 0.36 to 0.82 ms at 32 (64: up to 1.3 ms), so 9.1b-1 set it to 32; (5) lane 1 cell, refinery apron 3 x 5, factory apron 1 x 3, new profile numbers with defaults so the frozen `ai_fog`
  profile still reads; (6) a blocked power plant does not hold up the goal list; (7) the AI never sells in 9.1 (**reworded 12-11-2026, Tijmen: the AI may rescue itself from a money deadlock once per match and in that one rescue sell as many structures as it takes to cover the shortfall**, see the note below).*
  *12-11-2026 (WP9.1b-2, decisions taken while building the economy manager, no new profile number): (8) a harvester is ordered for every
  refinery up to `harvesters_per_refinery` (2) at once, ignoring `reserve` (that is for the army), so the goal list waits 2,200 credits for
  them: the whole list of `ai_base` stands at tick 8078, not 6518, and that scenario runs 10,000 ticks; (9) the silo is built only when no goal entry is
  open (a blocked entry counts as open), the store has been 90 percent full for two economy turns, and there are fewer silos than refineries;
  (10) a repair that never shows (a world without repair rules) is asked again after `blocked_ticks` only, which doubles as the backoff of a refused
  harvester order; (11) repair order is anchor, power plants and factories, harvester dock, the rest, two per turn, and only the anchor while an
  emergency build waits for money. Known consequence, which is what decision 7 now answers: a refinery lost at zero credits cannot be paid.*
  *12-11-2026 (Tijmen, decision 7 reworded; spec: design memo WP9.1c, "One sale per match"): **one rescue per match.** When an emergency build (the
  first refinery, a needed power plant) has been stalled for lack of money on two economy turns in a row and no income can arrive (no harvester or no
  complete dock), the AI sends `Sell` for the structures that cover what is still owed, once: the one with the smallest sufficient refund, else the
  smallest refunds added until the sum covers it, else nothing. Never the anchor, a harvester dock, a power plant, what the stalled structure
  requires or the stalled structure itself. If the simulation refuses every sale it tries again after `blocked_ticks` and the rescue stays unspent.
  It replaces "never sells"; selling for any other reason stays out of 9.1 (retreat and economy choices are WP9.4).*
  *12-11-2026 (Tijmen: the orchestrator's recommendations for WP9.1c hold; design memo `wp9.1c-ontwerp`): **9.1c is split in two**: **9.1c-1** production and scout
  (the production manager, the rally point and gather cell, one scout; the army only gathers) and **9.1c-2** [xhigh] the army (threat and defence,
  attack timing, target, marching and finishing; `ai_vs_passive`, `ai_raid`). A dedicated `scout` unit (role `scout`, 400 credits), one per match and at
  most one replacement (`scouts_max` 2, `scout_retry` 3000). The attack target will be the enemy construction centre (it is the win rule), only units at home
  defend and the attack is recalled only for the construction centre (all 9.1c-2). `gather_distance` 6 becomes **10** (inside the base before);
  `defend_ticks` 400 is for 9.1c-2, and the builder's measured values win over the memo's guesses. Production holds back the price of the next goal entry the
  construction turn is saving for, not just `reserve`. The frozen profiles of the older AI scenarios get `unit_mix: []`, so only their AI digests move, not
  their checksums. Built in 9.1c-1: nothing in `crates/sf_sim/` changed; the measured consequence of the holdback on M1's credits (first army unit at tick 15,020 in `ai_scout`, 17,867 in `m1_ai`)
  is in `docs/rules/ai.md`, "Production".*
  *12-11-2026 (decisions of the orchestrator after the first sweep of PR #128): **the scout is held back by `reserve` only**, a deviation from P3 (which holds back the next goal's price
  for every unit): it has to be bought early to find the enemy, and it delays the goal list by 1,960 ticks on `ai_scout` (measured). **The missing army on M1** (first army unit at tick
  15,020 in `ai_scout` and 17,867 in `m1_ai`, the real seat) **is solved in 9.1c-2 by an army floor**: `army_floor_value`, start value 1,000; below it production holds back only the `reserve`
  (not the next goal's price); the army value is the cost of the own army units, the queued mix items and what this turn has ordered already. Also decided: a factory that can make a harvester gets
  no rally point (a rally point on the vehicle factory cost 15 percent of the ore in 20,000 ticks, measured, more than the 10 percent limit); the gather cell and the 8 cells round it are kept free of
  the AI's own structures.*
  *12-11-2026 (decisions of the orchestrator for WP9.1c-2, built there): (1) **the army floor**: profile number `army_floor_value`; while the army value
  (unit costs of the own army units, the queued mix items and what the production turn running has ordered) is below it, production holds back only the
  `reserve`; the floor applies only while no attack has gone out yet or while the army defends. Start value 1,000; **built with 2,000** (measured on
  `ai_vs_passive`: 1,000 wins at tick 26,387, 2,000 at 14,659) and `max_wait` **6,000** (was 3,600: the first wave left before the floor was reached).
  (2) **The target is the enemy construction centre**; anything else only when it shoots back on the way. (3) **Only units at home defend**; the attack is
  called back only when the construction centre is hit (known gap, in `ai.md`: with the whole army out a hit elsewhere is answered by the towers only).
  (4) `defend_ticks` 400, the rest as in `normal.ron`, measured values win. (5) **A defeated AI stops**: no think once its player is defeated or the match
  is decided (`Observation::out_of_play`). (6) A structure the AI sells is dropped from `hp_seen` when the sale is sent, so a rescue sale is no attack.*
  *12-11-2026 (decisions of the orchestrator after the sweep of PR #129, built in its fix round 1): (1) a hit on the construction centre is an
  order change: every former attacker gets the defence `AttackMove` once, whatever its order (a marching wave too), under `resend_ticks` and
  the command cap. (2) The defeat clause of `out_of_play` is pinned by a three-player run (defeat while the match goes on). (3) **The army floor
  applies only while no attack has gone out and the tick is before `max_wait`, or while the army defends**, so it never holds the goal list past
  `max_wait` outside a defence. (4) The money around the first attack is traced and explained (one harvester's income), and the goal list with
  the floor and no attack is measured to 30,000 ticks (it does not complete: a gap). (5) An attack also ends when the structure being finished
  has not lost hit points for `attack_patience` while an attacker stands at the target. (6) The defence cell rule gets unit tests and a fence
  test. (7) The finishing `Attack` is sent and taken on the real world in a test; the owner filter is pinned. (8) Survivors of an ended attack
  walk home with `Move`, a retreat on purpose.*
  *12-11-2026 (decisions of the orchestrator, built in WP9.1c-3 and its fix round 1: economy before army): the goal list of both factions puts the
  **vehicle factory right after the refinery** (and with it the second harvester), before the barracks (option A of the opening design). Fix round 1, adopted on
  measurement: the **second refinery before the first tower**, **`attack_value` 2,000 = `army_floor_value`** (the first wave is value-driven, seat-independent) and
  `max_wait` **12,000** (was 6,000; it ends the floor and is the fallback; also the least gap between later waves unless `attack_value` is reached). Accepted risk: no barracks before
  about tick 2,900, so an early infantry rush by a human beats the opening. The target "goal list complete by 20,000 with the attack off" is met in `m1_ai` (19,777) and missed in
  `ai_vs_passive` (22,730); decision: the miss is accepted, its cause is the map's ore (174 cells in six fields of 3,480; the near field is mined out at about 9,000 to 10,000). Numbers and
  tables: `docs/rules/ai.md`, "The opening (WP9.1c-3)".*
  *14-11-2026 (orchestrator decision, open to Tijmen's objection): superseded, 20,297 since WP9.2a-2, see "The start-site advantage" in `docs/rules/ai.md`. The target becomes "goal list complete by 20,500 since WP9.2a-2 (measured 20,297)"; the bound in `crates/sf_game/tests/ai_in_game.rs` is 20,500, the exact pin 20,297 stays.*
  *12-11-2026 (orchestrator; design memo `wp9.2-9.5-ontwerp`): **the rest of phase 9 is built in the order 9.5a, 9.2a, 9.2b, 9.3a [xhigh], 9.3b [xhigh], 9.4, 9.5b.**
  9.5 is split: **9.5a** the AI-vs-AI tournament runner (`sf_headless tournament`, the match `m1_duel`, built first because every later WP changes army
  behaviour and today the only evidence is two scenarios against a passive opponent) and **9.5b** the 100-game report and tuning. The tournament runs
  on **shipped assets** through the game's loader, not on frozen copies; the match-to-AIs loop moved from `sf_game` into `sf_ai` (`match_ais`); a seeded
  jitter profile number is added **only if** fewer than about half the games are distinct, then in 9.2a. Built in 9.5a: the baseline of 100 games has 100
  distinct final checksums, which prove nothing (see the fix-round notes below: on coarse outcome keys 27 and 51 of 100, so the jitter is needed); it also shows that the normal AI decides only 7 of 100 games against itself (`docs/rules/ai.md`,
  "AI against AI (WP9.5a)").*
  *12-11-2026 (orchestrator, fix round 1 of WP9.5a, after the read-only sweep): (1) the seats of a tournament game are **read from the world and the AIs**, not from the schedule; (2) a decided
  game is part of CI (a fixture, `tests/tournament_decided.rs`); (3) every tick number of the record is a **count of ticks run**; (4) the **divergence of the games is measured by distinct outcome keys**
  (ending, ticks, last loss, attacks), per seating, not by distinct checksums, which spawn facing alone makes distinct; (superseded by the next note: the exact key is about as weak as the checksum);
  (5) after WP9.1c-3 merges, the 100 games are run again and both baselines stay in `docs/rules/ai.md`.*
  *13-11-2026 (orchestrator, fix round 2 of WP9.5a): the exact outcome key holds the exact last-loss tick and 92 of 100 games are capped, so it is about as weak as the
  checksum. On coarse keys Baseline A is **27 of 100** distinct for (ending, ticks, attacks per AI) and **51 of 100** with the last loss rounded to 1,000 ticks, at or below
  the memo's "about half". **The seeded jitter is needed and goes into WP9.2a** (profile number `timing_jitter_permille`, default 0 for frozen profiles, set in the
  shipped normal profile); its effect is measured there on the coarse key.*
  *13-11-2026 (WP9.2a, built; numbers in `docs/rules/ai.md` "Groups"): the army is in groups (`AiState::groups`, at most 4; the home is every army unit in no group): the home guard (G1), staging (G2), reinforcement (G3), partial defence (G4), chunked march commands
  and the seeded timing jitter. All new profile numbers default to off, and with them off the army acts as before (one command per list, `attack_value` as written), so frozen profiles, their digests and checksums did not move. **Measured against the profile as it was before (96 games, 48 per seat, start sites alternating, on main with repair rate 1):** the memo's numbers won 1 : 2 of the decided games; any guard cut the decided games from 26 to between 3 and 14 of 96. **Shipped: guard 0 (rule built and tested, off), staging patience 1800, jitter 0:** 82.9 % of the decided games (34 : 7; seat 0 16 : 5, seat 1 18 : 2; **from the south-west site 31 : 1, from the north-east 3 : 6**), `m1_duel` 76 decided of 100 (seats 38 : 38, sites SW 74 : NE 2).
  Open for Tijmen/the orchestrator: whether the guard should be a separate home army instead of a cut from every wave; the start-site advantage (WP9.2a-2).*
  *13-11-2026 (orchestrator, WP9.2a decision 1): **the home guard is built but shipped off** (`home_guard_permille` 0). Measured (fix round 1, 96-game duels against the old profile, both seats and both sites): every guard tried (100, 150, 250 permille) decided 3 to 14 games against 26 for the control and won 25 to 37.5 % of them; guard 0 with staging, reinforcement and defence won 72.7 % (patience 600) and 82.9 % (1800). The "Known gap" of decision 3 stays open; a separate home army is a candidate for WP9.3a.*
  *13-11-2026 (orchestrator, WP9.2a decision 2): **`stage_patience` is 1800**, not the memo's 600. Riflemen need 800 to 1,000 ticks to reach the staging cell, so 600 always ran out first and made the cell a waypoint. Measured (fix round 1, same duels): 72.7 % of the decided games with 600 against 82.9 % with 1800. The default 600 stays as a placeholder for frozen profiles (read only with staging on); a profile with staging on must have `stage_patience` below `attack_patience` (checked).*
  *13-11-2026 (orchestrator, WP9.2a decision 3): **the timing jitter is shipped at 0. This supersedes the note of 13-11-2026 above ("set in the shipped normal profile").** Staging already makes the games diverge. Measured (fix round 1, `m1_duel`, shipped profile, 100 games each): jitter 0 / 100 / 200 give 91 / 75 / 73 distinct coarse outcomes and 76 / 56 / 51 decided games. The rule is built, tested and off by data.*
  *13-11-2026 (orchestrator, WP9.2a decision 4): **chunking is a size bound on a command, not a speed measure**. A command carries at most `gather_group` (19) ids, and only when the rules of WP9.2a are on. Measured (`ai_perf.rs`, release, a wave of 45): one command of 45 ids 748 to 849 us for the launch step, three commands of at most 19 801 to 958 us; the cost is the per-unit path planning in the sim.*
  *14-11-2026 (WP9.2a-2, built; numbers in `docs/rules/ai.md` "The start-site advantage"): the AI's gather cell is never an ore cell and keeps 2 cells from its refinery (`gather_refinery_gap` 2), and every army unit is sent to it when it is made (`gather_everyone`), so a wave starts from one place (largest distance from the cell at launch: SW 7, NE 2 to 5 before; 1 to 4 after). Measured over 100 games of `m1_duel` per run: wins from the south-west site : north-east site **74 : 2 before, 38 : 10 after** (seeds 777 and 888: 76 : 2 before, 32 : 13 and 34 : 12 after); the first clash is even (army value left after 2,500 ticks 80,000 : 14,400 before, 40,200 : 22,400 after); the margin of `ai_vs_passive` is 751 ticks (was 92). **Costs, open for Tijmen:** the SW site still wins 71 to 79 % of the decided games, the map is not shown to be fair; fewer games are decided (48 of 100, was 76); the goal list in the `m1_ai` seat ends at 20,297, the 20,000 target of WP9.1c-3 is missed. A march leash (stop members that run ahead) was built, measured and removed: it evens the clash but decides even fewer games.*
  *14-11-2026 (orchestrator, WP9.2b-1 design decisions a, b, d, f, g; memo `wp9.2b-ontwerp`): the AI tallies the armed enemy units it sees (owner not its own, no footprint, armed; no remembered structures) as a peak count per kind that is forgotten `intel_ticks` after its tick; the lens question `counter_score` compares roles **per credit** by cross-multiplication in `u128`, never by raw score; a kind's value goes to the best role, the earlier mix entry winning a tie; the weight is `base * (1000 + counter_permille * share / 1000)` in thousandths with an upper clamp of twice the base and **no lower clamp**; the duel opponent is the frozen profile after #134; the rule ships on only if it beats a static mix with the rocket troopers doubled, otherwise the better static option ships and the rule stays built and off.*
  *14-11-2026 (WP9.2b-1, built; numbers in `docs/rules/ai.md` "Counter mix (WP9.2b-1)"): measured on `m1_duel`, 3 seeds of 96 games per row against the frozen profile after #134, wins as a share of the games played from each start site, site-balanced mean: control 22.9 %, counter 1000 37.5 %, counter 2000 40.3 %, static 4 : 4 : 3 49.0 %, 4 : 3 : 3 49.0 %, 5 : 3 : 3 49.7 %. The counter mix is worse than the control from SW, so **`counter_permille` ships at 0 (off)**. Fix round 1 (orchestrator decision 14-11-2026): a mix ships only if it also decides at least 124 of 300 mirror games (`m1_duel`, the candidate on both seats); the static mixes decide 110, 108 and 112 (control 139), so **the shipped `unit_mix` stays 4 : 2 : 3** and every pin of WP9.2a-2 stands (goal list 20,297, bound 20,500). The 55 % aim is not met. One deviation from the brief, written in the rules: the scout kind of the profile is never tallied, though it carries a pistol; a profile whose scout kind is also a mix role is refused at load.*
  *14-11-2026 (orchestrator, WP9.2b): **9.2b is only 9.2b-1, the tally and the counter mix; 9.2b-2 (the choice of an economy target) is dropped, and its budget goes to 9.3a.** The gate was measured on `m1_duel`, 3 seeds of 100 games, main 748eac0: the siege test is true at 1 of 2,461 launches; the enemy towers stand at gap 9 to 12 from the centre, just outside radius 8; the AI remembers an armed structure at only 46 % of launches; every economy structure lies within 6 cells of the centre; and a graded variant either always wins on its weights or wins only from the SW site. If target choice ever returns, it first needs economy structures placed away from the centre, a defence memory that survives to launch, and cover measured per target.*
  *13-11-2026 (orchestrator, WP9.1e): a read-only diagnosis found that the construction centre has no price, so its repair is free, and that at `hp_per_tick` 3 it out-healed up to five idle light tanks for ever and six needed 6,052 ticks (measured in a best-case fixture: tanks in range, never shot at, no towers, a defender with 0 credits). The rate is measured and changed to **1** in `assets/config/repair.ron` (data only). This is a **game rule that also affects the human player**: a power plant takes 30 s to repair instead of 10 and the centre 75 s from nothing instead of 25, the price of a repair is unchanged. The AI's attack has no kill deadline: it ends when the victim makes no new hit-point low for `attack_patience` (`stuck`) or no victim is in sight for that long; at rate 1 the measured stretch without a new low is 31 to 40 ticks for 2 to 12 tanks. A repair price for the centre and a pause of repair under fire were considered and are left to Tijmen (`docs/rules/repair_sell.md`, "The rate and the wave").*
  *14-11-2026 (orchestrator, WP9.3a): **9.3a was split.** 9.3a-1 = R2 (escalation after a failed strike) plus the harvester threat (the former 9.3a-3, because the gate 9.3a-0 showed the north-east player losing a harvester before its first structure hit in 178 of 300 games); 9.3a-2 **[xhigh]** = the retreat. **The done-when "at least 55 % of the decided games" of phase 9 is replaced by a site-balanced verdict**: a candidate profile plays 96 games per seed (8-cycle of start sites, seeds 458,758, 777 and 888) against a frozen copy of the shipped profile; w_site = wins divided by the games played from that site (an undecided game is a non-win); it ships when (1) mean(w_SW, w_NE) is at least the control mean plus 5 points, (2) each site is at least its control minus 5 points, (3) wins exceed losses on each site, and its mirror (`m1_duel`, 3 x 100 games) keeps at least the control's decided count minus 15. WP9.3a-1 (built; numbers in `docs/rules/ai.md` "Escalation and the harvester threat (WP9.3a-1)"): the control is 22.9 % (SW 47 of 144, NE 19 of 144; mirror 139 decided of 300); R2 at 250 and 500 permille (cap 8,000) gives 22.9 % and 22.9 % (mirror 137 and 141), the harvester threat 23.6 % (mirror **111**), both 23.3 % and 22.9 % (mirror 115 and 117): **no row passes, so `escalate_permille` 0, `attack_value_max` 0 and `harvester_threat` false stay shipped**; both rules are built, tested and off. Nothing shipped moved: every pin of the earlier phases stands (goal list 20,297, bound 20,500).*
- WP9.2 Operational: composing armies, choosing a target, gathering.
  *14-11-2026 (orchestrator, WP9.3c): **9.3a-2 (retreat) is parked** (diagnosis, read-only, `m1_duel` mirror: the undecided games are a defence lock; once a defender has two towers and the advanced defences a strike won 1 time in 1,325, no wave size breaks it, retreat does not touch it). **Gate, data only:** goal-list rows (towers, advanced defences, radar) in the 96-game duel against the frozen profile after #135 plus the mirror, shipped by the rule "highest mean that has mean at least control + 5 points, each site at least its control minus 5, wins above losses at each site, and at least 124 mirror games decided". **Decision (measured, `docs/rules/ai.md` "Defence lock (WP9.3c)"): the shipped goal list of both factions ends at the second refinery (no tower, advanced defences, radar or bunker): site-balanced mean 50.7 % against 22.9 % (SW 47.9 %, NE 53.5 %, wins above losses on both sites), mirror 290 of 300 decided (140 : 150).** Five rows only took armed structures out (two towers, one tower, one tower late, no tower with the radar, one tower and the advanced defences) and failed the rule on the NE site (wins below losses); the row that also dropped the radar but kept the Veyran bunker failed it with NE 63 : 63. The `m1_ai` goal-list end moves 20,297 -> 11,737 and its bound **20,500 -> 12,000** (this note is the dated record the bound needs). **Tower, weapon and unit balance is a human-facing decision for Tijmen and was not changed;** whether the computer opponent should have defences is his to confirm (an AI without towers is an easier base to attack). If it should, the next AI work is an economy-first target rule (WP9.3d), not retreat. *Fix round 1 (14-11-2026, orchestrator decision): the three-seed verdict was post hoc (`t0nr`/`t0nrb` chosen after seeing `t0`) and NE fails wins above losses on seed 458,758 alone (22 : 23), so one held-out seed (999, chosen before play) was run for `ctl` and `t0nr`: mean 50.0 % against 14.6 %, SW 45.8 %, NE 54.2 % (26 : 18), mirror 95 of 100 decided; four seeds pooled NE 103 : 78, SW 91 : 36. **It passes; the short list stays shipped.** Had it failed, the old list would have returned with all old pins.*
  *15-11-2026 (orchestrator, WP9.4a): 9.4a is built on the t0nr profile (the goal list ends at the second refinery): easy = the shipped list without the second refinery, slow (`think_interval` 40), poor and unorganised; hard = more at once (`max_parallel_builds` 2, three harvesters per refinery, escalation 250 / 8000), without retreat (9.3a-2 is parked). Data and the `tournament --profiles A,B` flag only; ladder in `docs/rules/ai.md` "Difficulty levels (WP9.4a)".*
  *08-12-2026 (decision Tijmen, WP9.4d): target band B. Hard beats normal in 75 to 85 % of the games, normal beats easy in 75 to 85 %, measured in pairs with swapped seats (`tournament m1_duel`). Data only: easy has two harvesters per refinery; hard thinks every 20 ticks, builds one structure at a time and launches by the clock at 10,750. Measured 84.2 % (hard) and 16.9 % (easy) on 704 games each of seed 999 (not used to choose, but looked at once before for hard: `max_wait` 11000 gave 85.4 %); table in `docs/rules/ai.md` "Levels tuned (WP9.4d)". The credits cheat of the unfair level stays WP9.4b.*
  *12-12-2026 (orchestrator, WP9.4b split): **the cheat of the unfair level is a per-player income bonus in permille on ore unloaded at a refinery** (option A of `wp9.4b-ontwerp.md`): it gives credits, never information, the fence stays. **9.4b-1** is the mechanism only (`World::with_income_bonus`, `f(d) = d * price * permille / 1000` cumulative on the delivered counter, no state, in the rules digest and the section-V checksum only when on, save format stays 7), called by no host and with no pin moved. **9.4b-2** (after 10.1c, which rebuilds `scenario/game.rs`, `matchplay.rs`, `runner.rs`, `sf_bridge` and `mission.rs`) owes the data file `assets/config/ai_bonus.ron`, the host calls after `with_money` in `scenario/game.rs` and `matchplay::configure`, the level-adjusted def at `runner.rs` ~4116, whether `sf_game`'s record carries the level, the `unfair` level and the tuning. Target band for 9.4b-2 (recorded now, measured later): unfair beats hard in 85 to 95 % of the games, pairs with swapped seats, as in 9.4d. Rules in `docs/rules/economy.md` "The income bonus".*
  *15-12-2026 (WP9.4b-2, built; numbers in `docs/rules/ai.md` "The unfair level (WP9.4b-2)"): **the unfair level is `unfair`, hard's profile under its own name plus an income bonus of 250 permille** (`assets/config/ai_bonus.ron`, only that number tuned; the hosts call `World::with_income_bonus` right after `with_money` in `matchplay::configure` and `scenario::game::configure_tables`, the bonus follows the profile name on the seat). Measured on `m1_duel`, pairs with swapped seats, unfair against hard: 150 = 51.6 %, 200 = 73.6 %, **250 = 90.6 %** (3 x 192 games, 88.0 to 92.7), 300 = 97.4 %, 500 and 1,000 = 100 %; **confirmed 90.6 % on the held-out seed 999 (704 games, 88.2 to 92.6)**, inside the band 85 to 95; the median win takes 16.5 minutes. 100 permille is below the control (31.1 % against 49.8 % at 0), not traced. **Decision (orchestrator, 15-12-2026): the command record carries the level** (`GameSpec.ai_level`, absent when no level was asked, so every older record is unchanged) because the bonus is part of the world; a save file already carried it (section `I`, and the bonus is in the rules digest). No pin moved (bonus 0 hashes as before: all 51 CI scenarios `--expect`, `golden.rs`); the new pins are the digest of the profile `unfair.ron` and the table. Follow-ups of review #204/#207 taken along: the overshoot bound of the full-store test is the ceiling, and `a_match_is_built_on_a_small_stack` (sf_game, 1 MiB) guards `Runner::build` and `matchplay::configure`.*
  *15-11-2026 (orchestrator, WP9.3b-0): **9.3b is split into 9.3b-0 (a data gate) and 9.3b-1 (focus fire, built only if the trace shows targeting decides the first clash).** 9.3b-0 measured `attack_value` 2400 and 3000, `stage_distance` 0 and 26 and one combination against a frozen copy of the shipped profile (`tools/sf_headless/tests/fixtures/normal_9_3c.ron`): the control (shipped against its copy) is 49.0 % site-balanced (SW 44.4 %, NE 53.5 %), mirror 290 of 300 decided; the rows reach 17.4 to 38.2 %; from the NE site four rows win 63.9 to 75.7 % (`st0` 22.2 %), from the SW site 0.7 to 12.5 %, and from SW the `av` rows do not launch at all in 127 of 144 games before they are attacked, so **no row passes and `assets/ai/normal.ron` is unchanged** (seed 999 not played). The trace of the first clash (64 mirror games): the first launcher's wave at contact is 2 units worth 1,400 against 6 worth 2,000 and it wins 3 of 64 clashes; 0.1 % of the clash shots go at a target with no weapon, so **targeting does not decide it in the control mirror (the only configuration traced) and 9.3b-1 as designed is not supported**; cohesion on arrival (the removed march leash, a staging cell that the SW site uses) is the candidate. Numbers: `docs/rules/ai.md` "Launch timing (WP9.3b-0)".*
  *15-11-2026 (orchestrator, WP9.3e-1): **wave cohesion measured, no row ships.** Built: `march_break_radius` (the staging leg as a formation `Move`, broken to the `AttackMove` when an enemy in `obs.visible` is within the radius) and `stage_search` (a staging cell along the line when the rings find none), both off by default; frozen profiles, `normal`, `easy` and `hard` unchanged. Rows (3 x 96 duel, 3 x 100 mirror, against `normal_9_3c.ron`): `ctl` 49.0 % (SW 44.4, NE 53.5, mirror 290); `fm8` 58.7 % (SW 71.5, NE **45.8**, mirror **215**; re-run on the final armed-only break); `fm6`/`fm12` 56.9 % measured with the earlier any-entity break, not re-run (the final code gives different games); `ss` = `ctl` byte for byte; `st26ss` 35.8 %; combination `fm8st26` 31.2 % (re-run, byte-identical). The march works on the clash (first launcher's wave at contact 6 units / 2,000, 41 of 63 at 1,800 or more against 0 of 64; it wins 26 of 63 instead of 3) but evens the fights (undecided mirror games 10 to 85 of 300) and costs the NE site; no row passes, seed 999 not played. Numbers: `docs/rules/ai.md` "Wave cohesion (WP9.3e-1)".*
- WP9.3 **[xhigh]** Tactical: target priority, retreating, focusing.
- WP9.4 Difficulty levels without cheating (reaction time, efficiency), plus one "unfair" level.
  *23-11-2026 (orchestrator, decision Tijmen "Ga verder met je advies"): **the AI line is split in two.** Tuning the levels (hard wins 99.3 % against normal; 9.4b "unfair") waits for a diagnosis of the start-site bias of `m1_duel` (north-east wins the mirror more often: hard 188 : 110, normal SW 44 % / NE 54 %). **9.4c goes ahead now** because it is UI and does not depend on balance, and lets Tijmen play the three levels himself, which nobody has done yet: `sf_game --match m1_ai --ai easy|normal|hard`, and a level button plus "Match against the computer" in the start menu, the levels listed in `assets/config/ai_levels.ron` (`docs/rules/ai.md`, "Choosing the level in the game"). `sf_sim` and `sf_ai` untouched, no profile number changed.* *(27-11-2026: the diagnosis is done and the bias accepted, so the level tuning and 9.4b resume; see WP9.6.)*
- WP9.5 AI-vs-AI in headless as a balance tool: 100 games, win percentage and duration per faction.
- WP9.6 Direction-free AI: three profile switches, built and **off by default**, that make the compass-dependent AI rules (placement ties, gather ring, scout quarters) relative to the enemy start site, measured as a tool.
  - WP9.6a (built): each switch, measured alone and all together (`sf_ai` and AI profile data only).
  - WP9.6b: **cancelled** (Tijmen 27-11-2026, below).
  *26-11-2026 (orchestrator, decision Tijmen "Ja"): **WP9.6 Direction-free AI**, split into 9.6a (build and measure) and 9.6b (turn on what the measurement supports). Diagnosis 23/24-11-2026 (read-only, `onderzoeker`): 2,000 mirror games per profile on `m1_duel`, seed 458,758: normal SW 923 : NE 1,033, hard NE 59.5 % of the decided games, easy NE 62.3 %. Ore, paths (87.1 cells), first refinery tick and first delivery are equal for both sites, but `m1` is not exactly symmetric (paths 14.7 / 17.7 against 16.3 / 16.5 cells), and three AI rules break ties by compass direction: `crates/sf_ai/src/placement.rs` sorts equal scores by `(y, x)`, `army.rs` `find_gather` takes the cells of a ring by `(y, x)`, the scout visits the quarters north-west first. Not touched: `exit_side` in `assets/config/unit_defs.ron` (it also holds for the human player's buildings) and the seat order inside a tick (`crates/sf_sim/src/command.rs`).*
  *27-11-2026 (Tijmen, after the WP9.6a measurement, "accepteren de scheefheid"): **the north-east/south-west bias of the AI on `m1` is accepted; `exit_side` and the seat order in a tick stay as they are; 9.6b is cancelled; the three switches stay off as a measuring instrument** (merged off, no shipped profile changed). Measured in WP9.6a (`docs/rules/ai.md` "Direction-free rules (WP9.6a)", 1,600 mirror games per row): on a symmetric map the three together make normal fair (NE 50.5 % [48.0, 53.0]); on `m1` they do not. **The level tuning (hard wins 99.3 % against normal) and 9.4b resume now**; they are measured in pairs with the seats swapped (site and seat balanced), so the bias is not measured along.*

- WP9.7a The AI's attack patience grows with the distance it has to march (`army.patience_per_cell` 45 in the four levels; `docs/rules/ai.md` "Attack patience by distance (WP9.7a)"). `m6` was no longer fair between its start sites; repaired in WP15.1e.
- WP9.7b (tried 25-12-2026, not merged): a wider money rescue (cancel queued units, sell for a lost harvester or a new refinery). Stalemates on `m6` 7 to 3 of 800, but `m7` moved from 47 to 50 % for site 0 to 58 to 64 %; cancelling alone kept `m7` even and saved nothing (`m6` 10 of 800). The code is on branch `wp/9.7b-money-rescue`.
- WP9.7c Hard back in its band against normal: `max_wait` 11500 (was 10750) in `hard.ron` and `unfair.ron`. The wider harvester body of WP11.12p had taken it from 84 to 68 %; now 80.9 % over 800 fresh games (`docs/rules/ai.md` "Hard back in its band (WP9.7c)").

**Done when:** the normal AI beats a passive player and loses to a good one; headless tournament runs without hangs.

### Phase 10 — Missions and editor
- WP10.1 (groundwork: `docs/mission-inspiration.md`) Scenario format: starting objects, players, goals, triggers (event → condition → action), teams. It absorbs the match file of WP7.6 (`assets/matches/m1.ron`: map, players, credits, starting objects) and turns the fixed win and loss rule of `sf_sim::outcome` into one goal among others.
- WP10.2 Trigger system in the sim (deterministic): time, entering an area, object destroyed, money, etc.
- WP10.3 Actions: messages, reinforcements, start cutscene, camera, victory/defeat.
- WP10.4 `sf_editor`: painting terrain, placing objects, editing triggers, testing from the editor.
- WP10.5 Campaign structure: mission sequence, briefing (cartoon), choices.
  - WP10.5a (built): the campaign format, its loader and checks, and `assets/campaigns/f1.ron`, in `sf_data` only (`docs/rules/campaign.md`).
  - WP10.5b: the game side (campaign menu, progress save, briefing playback, mission order). Built so far: the campaign menu, the progress file and the result screen of a mission (WP12.8-6, #336); briefing playback in game for F1-M01 and F1-M02 (WP12.8-7, #383); campaign mission difficulty levels (WP12.8-9, #387). Mission F1-M01 is built (WP12.8-1 #337, with its patrol WP12.8-5 #342; teams in the triggers WP12.8-2 #334 and WP12.8-4 #340; objectives and the mission's build list WP12.8-8 #346). Mission F1-M02 is built and playable (WP12.9-1 #374, 12.9-2 #377, 12.9-3 #378, 12.9-4 #380, 12.9-5 #381, 12.9-6 #382, 12.9-7 #384, 12.9-8 #386, 12.9-9 #388). The remaining eight F1 missions have no file yet.
  *17-12-2026 (orchestrator): **WP10.5 is split** into 10.5a (format, validation and the first campaign file, `sf_data` only, like 10.1a) and 10.5b (the game side). Choices between branches are **not** in v1: a campaign is a linear list of missions (a `choices` field may come later). An entry may have `mission: None` ("not yet playable"; every F1 entry has it today); a `Some` path is checked to load as a `MissionDef`. Each entry names its briefing script by path from the repo root; unlocks are kind names checked against `unit_defs.ron`, names without a definition go into `planned_unlocks`; **the canonical unlock source is `content/units.md` "Tech tree per campaign" and an unlock applies DURING its mission** (correction 17-12-2026: the first brief pointed at the `campaign.md` column), so the start roster is only `construction_center` and the function is `roster_for(campaign, defs, index)` (start roster plus the unlocks of missions `0..=index`); "full roster" is a flag; the campaign has a `start_roster`; interludes are entries with `after`/`before` a mission id.*

_Note 14-11-2026 (WP10.1 design, orchestrator; Tijmen allowed phase 10 to start in parallel with phase 9 as long as it does not conflict, and his rule is that the proposal holds if he does not answer; details in `docs/rules/mission.md`): (1) WP10.1 is split: **10.1a** the format and its validation in `sf_data` only (`MissionDef`, `crates/sf_data/src/mission.rs`; parallel with the AI work packages, touches none of their files), **10.1b [xhigh]** the goal model in `sf_sim::outcome` plus the bridge and one pinned scenario (after phase 9), **10.1c** the consumers move to `MissionDef` and `MatchDef` goes. (2) The name is "mission" (`MissionDef`); `--match` stays as an alias later. (3) "Teams" are scripted groups in the format, not alliances (alliances would be their own sim work package; targeting and the win rule both assume owner = side). (4) The trigger event and action vocabulary is fixed now as a provisional list (the lists of WP10.2 and WP10.3), so the editor has a target; the runtime may change it. (5) `NothingLeft` ships next to `NoStandingRoles` and `NoStanding(function)`; goals are `defeat` = any, `victory` = all. (6) No start-object extras (hit points, facing). (7) In 10.1b the default goal must reproduce today's code path and goals are hashed only when not the default, so no committed checksum moves; a mission with triggers or teams is refused at world build until WP10.2._
_Note 02-12-2026 (WP10.1b, orchestrator): the 14-11 plan had 10.1b wait until phase 9 was done, because it shares files with the AI lane. The AI lane is now quiet (WP9.4d and WP9.4b wait for a decision by Tijmen, no AI PR is open), so 10.1b goes now; it keeps out of the AI tuning files (`assets/ai/`, `sf_data/src/ai_profile.rs`). Built: the goal model in `sf_sim::outcome` (default goals run the old code path and are not hashed, so no committed checksum moved), `sf_bridge::mission_rules` (refuses triggers and teams until WP10.2), `sf_headless` reads a match file as a mission, and the pinned scenario `goal_roles` (CI list 48 to 49). Moving `sf_game`, `sf_ai/sites.rs` and `tournament.rs` and removing `MatchDef` stays WP10.1c. Details in `docs/rules/mission.md`._
_Note 05-12-2026 (WP10.2a, design memo `wp10.2-ontwerp.md` §8, decision Tijmen 02-12-2026: 10.2 takes `SetVariable`, `AddVariable`, `Win` and `Lose`; save format 7; edge plus latch): WP10.2 is split in five. **10.2a** the core in `sf_sim::triggers`: `TriggerRules` and its checks, the state, the stage between `reap` and `evaluate_match`, the firing rule, events `Always`, `Time`, `MoneyAtLeast`, `PowerShortage`, the variable conditions and `MoneyAtLeast`, `SetVariable` and `AddVariable`, checksum section `t`, the save gate `Unsupported("triggers")`. **10.2b** world events: zones and `EnterZone`, named objects, `Destroyed`, `ObjectStanding`, `AllDestroyed`, `Built`, the perf test. **10.2c** the save section `T`, restore checks, rules digest, format version 7. **10.2d** `Win` and `Lose` into the outcome. **10.2e** the vocabulary changes, `sf_bridge::mission_triggers`, the narrowed bridge refusal, the two pinned scenarios. Order a, b, c in a row; d after a; e last. Rules in `docs/rules/triggers.md`._
_Note 08-12-2026 (WP10.2b): the world events of the trigger runtime are in `sf_sim::triggers`: zones (rectangles of cells, at most 64, both corners included) with `EnterZone { zone, player }` (a live unit of the player in the zone, from the cell of its position; structures and other players' units do not count; zone occupancy is recomputed each tick and is not state), named objects `(owner, kind, cell, is_structure)` bound in the first step right after the command loop (`World::unbound_objects()` for the host; an unbound object counts as destroyed), `Destroyed` (gone by any way), the condition `ObjectStanding`, `AllDestroyed` (the `NothingLeft` rule of WP10.1b, looked at in a tick where `World::note_loss`/`note_gain` set `changed`, and at the first evaluation) and the momentary `Built { player, kind }` (this tick's completions and produced units; start objects are not completions). The rules are hashed once as a stored digest (review nit of #189), so the one literal pin of a world with triggers moved (measured cause in `docs/rules/triggers.md`); no pin of a world without triggers and no `.expected` moved. `tools/sf_headless/tests/trigger_perf.rs` measures the stage. The bridge still refuses every mission with triggers; the save section (10.2c), `Win`/`Lose` (10.2d) and the bridge and scenarios (10.2e) are still to do._
_Note 10-12-2026 (WP10.2c): a world with trigger rules saves. Save format 7: a 16th section `T` after `V` (the variables, the bound named objects, per trigger `done`, `pending`, `levels`, `since`, `fired`, and `evaluated`; empty in a world without trigger rules), 13 restore checks each with its own message and `Corrupt` case, and the gate `Unsupported("triggers")` is gone. The trigger rules enter the save rules digest only when the world has them (decision Tijmen 08-12-2026, choice 6 of `wp13.3b-ontwerp.md`): a world without triggers keeps its v6 digest byte for byte, pinned by literals. The moved pins, each for format 7 and the new section only: the `ai_raid` save file (`PINNED`, 55,296 to 55,301 bytes, measured as the version, the section count and the empty `T`), the fuzz sample's swap count (`SAMPLE_SWAPS`, one more section pair), `the_header_is_pinned` (version 6 to 7, 15 to 16 sections) and `the_new_tags_are_pinned` (the tag list gains `T`); no `.expected`, `golden.rs` or checksum pin moved. The v6 file of `ai_raid` at tick 970 is committed as a fixture for the migration of WP13.3b-2 and refused by this build. Rules in `docs/rules/save.md` (*WP10.2c: triggers*). Still to do: `Win`/`Lose` (10.2d), the bridge and scenarios (10.2e), the v6 to v7 migration (13.3b-2)._
_Note 11-12-2026 (WP10.2d): the trigger actions `Win(p)` and `Lose(p)` run into the outcome. The stage collects the verdicts of the tick in file order and hands them to the outcome, which forces its check in that tick, before `evaluate_match` decides: `Lose(p)` defeats `p` in this tick, `Win(p)` defeats every other undefeated player in this tick and wins (also when its victory goals do not hold), in both the default path and the goals path. A `Won` result still has everyone else defeated, two `Win`s for different players are a draw, a `Lose` and a goal defeat of the other player in one tick are a draw, a verdict for a defeated player or after the result does nothing, and each player gets one defeat tick. The checks (a player of the match, and match rules present) run in `World::with_triggers` (`ConfigError::TriggerVerdictNoMatch`, `TriggerVerdictPlayer`). The rules hash gets tags 2 and 3; no existing digest, checksum or `.expected` moved, and the verdict list is scratch (not hashed, not saved). The bridge still refuses every mission with triggers; the vocabulary, the bridge and the scenarios are WP10.2e. Rules in `docs/rules/triggers.md` (*Verdicts*)._
_Note 12-12-2026 (WP10.2e, orchestrator decisions a to d): the mission file speaks the simulation's trigger vocabulary (`EnterZone { zone, player }`, no trigger `owner`, `Time` from arming, `MoneyAtLeast` with `>=`, `VariableAtMost`, `AddVariable { amount }` that clamps, at most 256 named objects), `sf_bridge::mission_triggers` compiles a mission's zones, variables, named objects and triggers (`None` without any, so no pin moves), and `mission_rules` no longer refuses triggers: the bridge refuses teams and the WP10.3 parts (`TeamAlive`, `Message`, `SpawnTeam`, `DisbandTeam`, `RevealZone`, `CameraTo`, `Destroy`, `ForceTrigger`) at world build, naming the trigger and the part. **Headless only**: `sf_headless` applies the rules after `with_match` and refuses a run whose named object the start commands did not make; the game still reads `MatchDef`, which refuses a mission file with triggers, so the game side moves to WP10.1c (`MissionDef` everywhere), which owes three things: (1) the call of `sf_bridge::mission_triggers` plus `World::with_triggers` after `with_match` in `sf_game` (matchplay, playfield); (2) the same in `tools/sf_headless/src/scenario/game.rs` if game scenarios carry triggers; (3) the refusal of a non-empty `unbound_objects()` after the first step in the game. The plan has no separate 10.1c line: it is the `MatchDef` removal of the 14-11 note plus these three items. Two pinned scenarios, `trigger_hold` (`Won(0)` in tick 600, base of player 1 standing) and `trigger_ford` (crossings in ticks 130 and 531, win in 532), CI list 49 to 51. No existing pin moved. Details in `docs/rules/triggers.md` and `mission.md`._
_Note 12-12-2026 (WP10.1c, orchestrator decision): `MatchDef` is removed; every match file (`assets/matches/*.ron`, `--match`) is read as a `MissionDef` by the game, the AI, the tournament and `scenario/game.rs`. The game builds its world with the mission's goals and trigger rules (`playfield::with_match`), refuses a mission with teams or WP10.3 parts with the bridge's message, and every path that steps a world with trigger rules refuses an unbound named object through `sf_bridge::refuse_unbound_objects`. Saves and replays of a trigger match are tested. The one pin that moved is `trigger_hold` (the `Lose(0)` that read backwards became `Win(0)`; measured cause in `docs/rules/triggers.md`). Details in `docs/rules/mission.md` (*The game reads a mission*)._
_Note 15-12-2026 (WP10.3a, orchestrator decision): **WP10.3 is split.** **10.3a** is the five actions that need no teams: `Destroy(object)`, `ForceTrigger(trigger)`, `Message(text)`, `RevealZone(zone, player)` and `CameraTo(zone, player)`. **10.3b** is the teams: `teams`, `TeamAlive`, `SpawnTeam`, `DisbandTeam` and the team orders; it is built after 10.3a (both touch `sf_sim`, built one after another). The start cutscene and the victory/defeat screens of the WP10.3 line go to **10.3b or later**: 10.3a gives the host what such a screen needs (`Message`, `CameraTo`, the verdicts of 10.2d and the match banner of WP7.6), but no scripted sequence. Decisions of 10.3a: an action that changes the world (`Destroy`, `RevealZone`) is carried out after the pass, in the order the actions ran; `Destroy` goes through the death path of the weapons; `ForceTrigger` runs in the same pass right after the forcing trigger, first in first out, each trigger at most once per pass; `Message` and `CameraTo` are notes for the host (`World::trigger_notes`), not state and not hashed apart from their indices in the rules digest; `RevealZone` marks the zone explored for the player for good. No existing pin moved; the scenario `trigger_actions` joins the CI list (51 to 52). Details in `docs/rules/triggers.md` (*The actions of WP10.3a*) and `mission.md`._

### Phase 11 — Presentation and UI
- WP11.1 Sidebar à la classic RTS: build tabs, queue, money, power bar. The build menu needs its own picture field in `unit_defs.ron`, separate from `icon` (since WP3.6 `icon` is the name of the strategic map icon). *Brought forward before M1 by decision of the orchestrator, 01-11-2026: M1 is "the first moment to really play", and the WP6.5 debug keys (U, I, O, G) are not a way to play. It needs production (WP6.5) and is stacked on it; power (WP6.4) is not built yet, so the power bar is a hook that shows a neutral bar until WP6.4 fills it (WP6.4 has since filled it, `docs/rules/sidebar.md`).*
- WP11.2 Voice responses on selecting, moving, attacking (analysis §15), with a brake against spam. *Brought forward after the M1 play (Tijmen, 08-11-2026): next after WP7.7, see the queue under M1.* *15-11-2026 (Tijmen): **WP11.2b** gives the three events a voice without Red Alert files: three English lines of our own per event, spoken by the Piper voice en_US-joe-medium (CC0 dataset; chosen by Tijmen by ear from joe and norman) and passed through our walkie-talkie filter in `tools/sf_voice_gen`, bank variants picked per play; `--ra-audio` still wins. `docs/rules/voices.md` section 3a.* *16-11-2026 (Tijmen, 15-11-2026: "bouw dat in"): **WP11.2c** adds 19 status announcements ("Unit ready", "Base under attack", "Power low", ... ) in the same Piper joe voice and filter, raised in the presentation only from the snapshot, the shown effects events and the sim's refusals, for the local player, with a brake (one at a time, a repeat gap per event, 20 s for an attack) and one voice channel shared with the unit voices; a mapped Red Alert line wins with `--ra-audio`. `docs/rules/announcements.md`.* *17-11-2026 (Tijmen, 16-11-2026: "maak van de stem meer variaties ... voor beide zijde andere stem", previews approved "Goed, bouw in", "Ja, cori"): **WP11.2d** gives `unit.select` nine lines (six new joe lines) and the Veyran side its own voice, the Piper voice en_GB-cori-high (LibriVox, public domain) through the same filter, in the bank events `unit.<kind>.veyran`; the voice follows the faction of the leading (lowest id) unit, Neutral is silent, `--ra-audio` still wins for both sides, the announcements stay joe. Presentation only. `docs/rules/voices.md` section 3c.*
  - WP11.2e Feedback for a refused queue command (queue full, nothing to cancel; decision Tijmen 18-12-2026): a line in the top-bar refusal and a generated two-tone signal (event `announce.refused`), the words in `production_look.ron`. Planned, no branch yet.
- WP11.3 Sound: positional, volume by zoom (farther away = quieter and less).
  *WP11.3b (decision of the orchestrator, 11-11-2026, under Tijmen's rule "your proposal holds if I do not answer"): CC0 fight sounds so the shipped game is not silent in a fight without the player's Red Alert files. Source: **generated by our own tool in the repo** (`tools/sf_sound_gen`, integer maths, seeded noise, filters and sweeps; the files are committed, a test checks they match a fresh run), not downloaded packs: no network dependency, no third-party licence, reproducible. A downloaded CC0 pack stays the fallback only if a generated sound proves unusable. Every fight event of `bank.ron` gets a sound, also the four Red Alert has none for; with `--ra-audio` the Red Alert sound still wins where `ra_mapping.ron` maps one. Volumes are set so a 20-tank fight is not louder than the music at the default settings (changed in WP11.3c); all new files together stay under 2 MB.*
  *WP11.3c (16-11-2026, Tijmen compared the CC0 sounds with the Red Alert originals: "geluid alles duidelijk zwakker. meer power er in", and the unit destroyed, demolition fire, bullet impact, precision impact, miss impact and bullet fire sounds "moeten heel anders"): every fight sound gets a sub thump, a harder transient, soft saturation, echoes and a higher bank volume (0.5 to 1.0, was 0.125 to 0.35); six sounds are redesigned with three variants each (`unit.destroyed.infantry` with a synthesised pain cry, `weapon.fire.demolition`, `impact.bullet`, `impact.precision`, `impact.miss`, `weapon.fire.bullet`); the cue limiter looks back in time (`positional.max_load_gain`, a floor, protected priorities) and a master limiter on the main track (`limiter` in `audio.ron`) stops clipping of fight + music + voices; the voices and announcements are raised to 0.95; the loudness rule against the music is now about the steady-state RMS (at least twice the old and at most 1.8 times the music's) instead of peak against peak; this rule replaces WP11.3b's "not louder than the music"; Tijmen confirmed it on 18-11-2026 ("ja en mag 5db hoger zijn"). Details and measurements: `docs/rules/audio.md` section 3c. Tijmen listened to the release build of PR #157 on 18-11-2026 and said "Ja, merge".*
- WP11.4 Music: dynamic (calm/combat). Optionally plays original Red Alert music (B11) through the WP11.7 loader. The existing `ra_audio` setting (`assets/config/audio.ron`, `--ra-audio`) turns it on too; there is no separate music switch. A `music: (calm: [...], combat: [...])` section in `assets/audio/ra_mapping.ron` assigns tracks (names or `#id`s) to the moods. The shipped section is empty: Staalfront ships no list of Red Alert track names (B5; at most a single name checked by `onderzoeker`), and the player fills it in with the F1 sound browser. A mood with an empty list plays all tracks of the Red Alert music archive (`SCORES.MIX`). Several tracks per mood play shuffled (presentation side, not in `sf_sim`). A missing or unreadable track is skipped with one warning, and a mood with no playable track uses the default music (CC0, or silence if there is none), without error; the same holds without Red Alert files. Music is streamed or decoded when needed, never decoded up front with the sound effects. Tests use only generated fixtures, never real Red Alert files. The WP updates the README section on original Red Alert audio and docs/architecture.md §16.
  *WP11.4b (brief of the orchestrator, 15-11-2026, on Tijmen's request for a replacement): own generated music so the shipped game has music without the player's Red Alert files. `tools/sf_music_gen` (integer maths, a small sequencer, our own FLAC encoder; files committed, a test checks them against a fresh run) writes `assets/audio/music/calm.flac` (84 BPM, D minor, 68.6 s) and `combat.flac` (128 BPM, D minor, 67.5 s), 3.5 MB together against a budget of 4 MB; `bank.ron` has `music.calm` and `music.combat` and `audio.ron` `music.fallback` names them. Red Alert tracks still win with `--ra-audio`. Rules: `docs/rules/audio.md` section 3d. Tijmen listened on 15-11-2026 and said "muziek is goed".*
  *WP11.4c (16-11-2026, Tijmen heard a float preview and said "Ja, bouw in"): an orchestral layer of real CC0 samples (VSCO 2 Community Edition, Versilian Studios / Sam Gossner) in the combat track: timpani, trombone, horn, tuba, cello, crash, bass drum, gong, played by an integer sampler in `tools/sf_music_gen` from 32 committed samples (3.0 MB); `combat.flac` 2,052,329 bytes, budget unchanged, peak unchanged. Rules: `docs/rules/audio.md` section 3d-2.*
- WP11.5 Menus, settings (keys, sound, graphics), accessibility (colorblind colors, UI scale). *Split by decision of the orchestrator, 03-11-2026: **WP11.5a** (menus: start menu, pause menu with restart, settings for keys, graphics and accessibility, `docs/rules/menus.md`) and **WP11.5b** (the sound settings: volume sliders and the Red Alert audio switch). The sound belongs to the audio work Tijmen does in another chat, so 11.5b is built later in agreement with it; 11.5a leaves a marked empty "Sound (WP11.5b)" section in the settings screen with no controls. M1 needed a way to start a match, pause and restart it, which 11.5a gives.* *11-11-2026: the audio is built in this chat (Tijmen, 09-11-2026), so the condition "in agreement with the audio chat" is met and **WP11.5b** is built: master, music, effects and unit-voice volumes (the voices split from the effects as their own group), the original Red Alert audio switch with the folder and `--ra-audio` winning for a run, saved in the settings file (`docs/rules/menus.md` "Sound").*
- WP11.6 Real models and textures replace the placeholders (see §10 assets).
  *WP11.6 split and decisions (orchestrator, 14-11-2026, after Tijmen: "do 11.6, then choose the style that fits best and do 12 with it"; design memo of `onderzoeker`): source = **our own Rust generator `tools/sf_model_gen`**, outputs committed in `assets/set_v5/` and pinned like `sf_sound_gen` (hosted AI generators and CC0 packs weighed and not chosen: textured high-poly meshes without our node tree, team material or faction looks, and the renderer refuses textures). Style **G "semi-realistic, bright"** (Tijmen 14-11-2026, from Canva concept sheets made at his request; not shipped): realistic proportions with detail as real geometry, baked ambient occlusion and colour variation in the vertex colour, Meridian sand/olive and rounded, Veyran steel blue-grey/gunmetal and angular with a small fixed crimson accent, team colour as bands and panels (`docs/art-style.md`). Style F (realistic with textures and shadows) is the later target of a separate engine WP. Infantry keeps the set v3 figures (re-wired in 11.6b; only missing ones generated); set v4 stays until 11.6c; no texture support now. Split: **11.6a** kit + six models + contact sheet, two in-game shots and one restyled cutscene frame, then stop for Tijmen's style check; **11.6b** units; **11.6c** buildings and states; **11.6d** decor and wrecks; **11.6e** terrain palette.*
  *WP11.6r (orchestrator, 15-11-2026, after Tijmen: "the models are still blocky"): a shape refinement round 11.6r before 11.6d. Kit level only, every model regenerated: smooth normals on turned surfaces (crease 40°, no facet variation there), a bevel rule for every box of 240 mm and up (8 % of the smallest side, 20-120 mm, bottom edges of closed boxes too), recipe bevels half as wide again in LOD0, at least 16 segments on round parts in LOD0; budgets vehicles 4000 / 1200 / 300 and buildings 8000 / 2400 / 500 (ceilings, not targets). Then 11.6d (decor and wrecks), 11.6e (terrain) and the style F engine WP.*
  *WP11.6p (orchestrator, 15-11-2026, after Tijmen: "the images must be much more realistic in colour", "the most gain comes from using realistic colours"): style G is now **"semi-realistic, muted"**. Colour and bake only, no geometry: `model_palette.ron` holds muted albedo values (Meridian warm sand and olive, Veyran cool grey-blue, neutral grey-green, Network graphite; lifted a step over the sampled Canva colours because a top face renders at about 0.95 of its albedo and a side at 0.5-0.8), the bake has a low highlight, worn-paint edges and a dust gradient towards a warm earth colour at the ground. The Canva restyles are reference only and not in the repo. Terrain stays bright until 11.6e (reference colours for it from the same shot: dark olive `#4F511B`, `#484E17`); the team stripes stay full strength and unshaded until a small renderer WP (shaded or muted team colour, contact shadow, ambient). Rules in `docs/art-style.md` sections 1 and 5.*
  *WP11.6e (21-11-2026, terrain palette; data and tests only): the terrain follows the muted style G. `terrain_look.ron` gets dark olive grass (reference `#4F511B`/`#484E17` as numbers, rendered mean (76, 79, 25)), a packed-earth road, a dark grey-teal water, a warm light grey rock, a copper-brown ore whose ground matches the 11.6d nuggets and a dark timber bridge; ore levels, flecks, minimap colours and the shore band move along. Readability of Meridian and Veyran on every type, as baked and lit at every level of detail, is a committed test (`crates/sf_render/tests/terrain_readability.rs`); the old minimap wording rules (grass green, water blue, road light tan, bridge light wood) are restated for muted colours and listed in `docs/rules/terrain.md`; the 50-apart minimap rule still holds (closest pairs 51 to 53). Five terrain goldens re-pinned (terrain colour only, measured). Pictures in `docs/screenshots/wp11.6e/`. No sim, model or player colour change.*
  *WP11.7a-f, the photoreal route (28-11-2026, Tijmen: "Makehuman"; research `onderzoeker` 28-11-2026; the letters follow the number 11.7 of the audio loader below, which keeps its own bullet): photorealistic infantry by MakeHuman bodies (CC0), our own uniforms, CC0 animation clips, and engine work. At the default zoom a figure is about 20 px, so grounding and a muted albedo matter more than detail. **11.7a** contact shadow under every unit (built 28-11-2026: one instanced decal draw, per-class look in `assets/config/shadow_look.ron`, `docs/rules/shadow_look.md`); **11.7b** textured materials (UVs, base colour, a material bind group); **11.7c** the team mask in a texture; **11.7d** the MakeHuman pipeline (Blender outside the Rust build, own uniforms); **11.7e** skinning and animation clips (a baked animation texture; Quaternius CC0 clips); **11.7f** the infantry set. Shadow maps (a cast shadow from a light) and PBR with normal maps stay later WPs. The shaded or muted team colour and the ambient term named under 11.6p remain open. 11.7d-0 spike built 29-11-2026 (`docs/pipeline/makehuman.md`).*
  *WP11.7b (28-11-2026): base-colour textures in the renderer (embedded PNG on `TEXCOORD_0`, sRGB with mips, a material bind group per texture, a 1x1 white texel for every untextured mesh so the vertex-colour path is bit-identical); `docs/conventions.md` §12, `docs/progress.md`.*
  *WP11.7c (29-11-2026): the team mask is the alpha channel of the base-colour PNG (mask = 1 - alpha; masked texels take the player colour times the texel's brightness; team vertices unchanged; `sf_asset_check` rule `team-mask`, band 3-25 % of the visible texels); `docs/conventions.md` §12, `docs/art-style.md` §3, `docs/progress.md`.*
  *WP11.7e (29-11-2026): 11.7e split in 11.7e-1 engine and 11.7e-2 clips on unit states. 11.7e-1: skinned meshes and clips baked into one animation texture per model, a skinned pipeline beside the rigid one, `Animator` on the render side only; `docs/conventions.md` §12. 11.7e-2 built 29/30-11-2026: clips on unit states (idle, walk, fire, die; `AnimBook` in `sf_game`, `assets/config/anim_look.ron`), a trial rig from the engine's own writer, `sf_game --anim-trial`; the Quaternius library did not fit (65 joints, 13,744 triangles, no rifle clips); `docs/conventions.md` §12.*
  *WP11.7f-0 (10-12-2026): our own clips and a rifle for the MakeHuman rifleman, generated in Rust (`sf_render::glb::rifleman_clips`; `assets/dev_anim_v1/meridian_rifleman_anim.glb`; clips idle, walk, fire, die; the `walk` clip is a jog planted at 2.8 m/s, the speed of the rifleman, per model in `anim_look.ron`); `sf_game --anim-trial` draws it. `docs/conventions.md` §12, `docs/pipeline/makehuman.md`. **11.7f still owes**: the figure in the roles of `unit_defs.ron` and a general shape-to-file stride mapping (now only the trial role), a rifle that fits the LOD2 bounds (checker warning), cross-fade and layered fire-while-walking clips, prone and other poses, per-faction textures and the team mask check in a match, and the look at the real zoom in a match instead of the trial.*
  *WP11.8-0 (30-11/01-12-2026): 11.8-0 vehicle pipeline spike built 30-11/01-12-2026 on the owner's PC: one textured tank, dev flag --vehicle-trial; `docs/pipeline/vehicles.md`.*
  *WP11.10 photo terrain (01-12/02-12-2026, Tijmen: terrain with Blender, "ga verder"): 11.10-0 spike (grass and road tiles from CC0 sources, drawn behind `sf_game --terrain-photo`, with a repeat fix; `docs/pipeline/terrain.md`); **11.10a** (02-12-2026) tiles for rock, the bridge and four ore fill levels, eight tiles in all, still behind the switch (ore as four tiles; the bridge misses the grid bar, 0.188 against 0.10, a known miss (cause not found) that 11.10b must close or Tijmen must accept before the photo look becomes the default; repeat-fix patch size 12 m to 8 m); **11.10b** makes the photo look the default and re-pins the goldens, with a bench on a quiet laptop; **11.10c** texture-following borders, the shore and the ore fill blend. Decor and a better water look are their own WPs.*
  *WP11.8a (02-12-2026): shared `tools/blender_kit` (GLB, PNG, raster, mesh and paint modules extracted from `tools/vehicles`; the three Blender tools use it, outputs byte-identical), the design-sheet schema and validator, the texture register `tools/blender_kit/textures.json`, and in `sf_asset_check` the rule `team-mask-top` (team mask seen from above, 5-40 %); `docs/pipeline/blender_kit.md`.*
  *WP11.8b (02-12-2026, Tijmen: "pak op hier"; he allowed engine extensions where needed for the photoreal route): engine side of the vehicles, render and presentation only, `sf_sim` and `sf_ai` untouched. A fixed barrel pitch per weapon and a barrel recoil after a shot (numbers in the new `assets/config/vehicle_look.ron`), exhaust smoke at an `fx_exhaust*` anchor of a moving vehicle (the `exhaust` section of `effects.ron`). On in the shipped game: the howitzer is drawn raised and cannons slide back; exhaust needs a model with the anchor (set v5 has none). Rules and gaps: `docs/rules/vehicle_look.md`, `docs/conventions.md` section 12. Open for 11.8a/d: the `fx_exhaust` node in the tank source; track UV scroll and wheels stay 11.8c.*
- WP11.7 Original Red Alert audio (B11), optional, in `sf_audio`: reader for `.mix` archives (including Red Alert's encrypted headers: RSA-wrapped Blowfish key) and decoder for `.aud` (Westwood ADPCM and IMA ADPCM) to PCM; a mapping file in RON from Red Alert sound names to Staalfront sound-bank events; setting "Use original Red Alert audio" with the path to the player's install or freeware download. Missing or unknown files fall back to the CC0 sounds without error. Tests use only fixtures generated in the test itself (own encoder), never real Red Alert files; CI never needs them.
- WP11.11 Look v2, engine (15-12 to 18-12-2026). On `join/look-v2`: a-0 grade preview, a the war grade, b light as data and muted team colour, c sun shadow map, d MSAA 4x, e ground decals, f lit soft smoke, g cutout foliage and wind, h normal maps, roughness and metal plus the painter's detail image, i SSAO, o vehicle part animation. PR open, not on the base (18-12-2026): k distance haze (#253), k-2 haze mask (#259), l bloom (#257), p dust trails (#266). Notes in `docs/progress.md`. **11.11l2** small-arms glow (23-12-2026): the rifle's flash and spark are a brief small spark, `effects.ron` only (`wp/11.11l2-small-arms-glow`). **11.11k3a** haze colour by day (23-12-2026): the day and overcast haze colours darker so the lightness step at the edge of a unit's clear island goes, `light_look.ron` only (`wp/11.11k3a-haze-colour`); the far-column probe says no light reaches 10.5 with the unit at haze 0, so the screen-space rim (11.11k3, `docs/handover/2026-12-18/notes/buildplan-11.11k3-haze-rim.md`) is still to build. **j4a ore ground (23-12-2026)**: chunks of orange, faceted ore stone with dark gaps on the cracked earth from a generated tile, whole stones go as a field empties (a rank per stone), frayed edge, repeat break and calm from afar in the terrain shader; the painted ore stays for games without the splat tiles.
  *WP11.11v (25-12-2026, PR #341): the start no longer waits for the shaders of the ground. The window opens first; the scene, the sound, the UI pipeline, the ground and the mip chains are made on threads; the menu works meanwhile, and a game that is started before its ground is there waits behind a loading screen. `docs/rules/menus.md`, "While the ground is made".*
  *WP11.11r (27-12-2026): lit windows. In `dusk` and `low_dusk` the panes of the v6 buildings glow; the Veyran openings carry two uprights and a crossbar and fall off downwards. `docs/rules/light_look.md`, "Windows".*
- WP11.12 Set v6, models (15-12 to 18-12-2026). On `join/look-v2`: a Rust texture painter, b every vehicle painted, f `tools/sf_fx_gen`, g likeness harness, h vehicle kit, i architecture and prop kit, j and j2 tanks, light tank, artillery and harvester, k wheeled vehicles and vessels, l-0 to l-6 the Meridian player structures, o prop models, p collision bodies of the v6 vehicles. r terrain tiles (#268, merged).
- WP11.12v Working buildings (27-12-2026): finished, living buildings in sight smoke, steam and light the ground from the anchors of their models; picture only. `docs/rules/effects.md` "Working buildings".
- WP11.13 Infantry v6: own skeleton and lofted bodies, soldier kit and painter, gear for every role, a procedural clip library, cross-fade and upper-body layer in the engine, the roles in the game (packages a to g; plan of 17-12-2026). Built so far (notes in `docs/progress.md`): 11.13a the painted rifleman, 11.13c the riflemen's jog, fire and fall, 11.13b-1 (#325) rocket trooper, engineer and scout of both sides, 11.13b-2 (#328) the last seven soldiers (sniper, medic, combat engineer, demolition pair, heavy gun team, civilian, technician): every soldier of the game moves.
- WP11.14 Props (16-12-2026). On `join/look-v2`: a definitions and props file, b props in the simulation, c crushing, d saving and loading (save format 8), e props in the game (PR #229 closed 17-12-2026, the work went on in the j/k branch), i props drawn, j fall, dust and smoke, k force fire on props and ground with Ctrl.
  - WP11.14l (destroyed buildings), l-5: the seven Meridian structures leave a cold ruin of their own (`ruins` of `wrecks.ron`); the Veyran power plant (WP11.14v1), barracks (WP11.14v2), refinery (WP11.14v3), construction center (WP11.14v5), vehicle factory (WP11.14v4) and radar (WP11.14v6) have their own; the other Veyran structures and the rest keep the rubble of their footprint.
  - WP11.14v (the Veyran structures in set v6), v0: shared shells (concrete hall, plate shed, lattice gantry) on two probes, not in the set or the game; v1: the power plant in the set and the game; v2: the barracks; v3: the refinery; v4: the vehicle factory; v5: the construction center; v6: the radar; then the others, one by one.
- WP11.16 Test opt-level: PR #236 closed 17-12-2026 (owner: WP0.9 had put opt-level 1 on main; no further gain measured). WP11.16b CI runs every test binary (`fail-fast: false`): on `join/look-v2` 17-12-2026, PR #246 to main open.
- WP11.17 HUD. Merged via `join/look-v2` (main with #276): a one UI theme for menus and HUD (#267), h build pictures rendered from each role's own model (#269), g the whole HUD in one draw call from one atlas (#273), i the HUD deck: the layout, the deck, the minimap block, the selection slot and the notice strip (#294). **11.17i-2** second part (23-12-2026, `wp/11.17i-2-hud`): the filled selection panel (one thing, a group, a factory's queue as tiles), the second review's F1 to F3, the match opening in the play rectangle, the `hud_edges` setting, `--no-hud`; notes in `docs/progress.md`, rules in `docs/rules/hud.md`. **11.17m-1** (#311): plates painted in the shader, one height, new pictures. **11.17m-2** (24-12-2026, `wp/11.17m-2-hud-steel`): the steel frame in the colour of the side, power gauge, control groups, credits as lamp figures, the plate with the time and the units, alerts, calm selection marks. **11.17m-3** (#321) the radar map, **m-4** (#322) painted cards and tile states, **m-5** (#327) signs and command buttons, **m-6** (#335) portraits of the selection and HUD motion, **11.17n** (#338) the HUD and menus in dark steel (notes in `docs/progress.md`). Open of the HUD 2026 plan (`docs/rules/hud.md`, "Not done"): keys on the tiles, an alert's place on the map, upright pictures for the group cards, motion of the pips and the power gauge, glass.
- WP11.20 Fight look. **11.20c** (25-12-2026, `wp/11.20c-craters`, #349): craters with relief, in the colour of the ground they are dug in, none on water or a bridge; `docs/rules/decal_look.md`.

### Phase 12 — Cartoon cutscenes
See §9 for the design.
- WP12.1 Script format (RON) for scenes: layers, characters, poses, movement, camera, dialogue, sound, timeline.
- WP12.2 Player in `sf_cutscene`: cutout animation (jointed 2D figures), easing, transitions, subtitles, skipping.
- WP12.3 Lip-sync: mouth shapes from speech files (Rhubarb Lip Sync, offline), stored as a time series.
- WP12.4 Video fallback: WebM/AV1 playback for scenes delivered as video. **Deferred** (orchestrator, 17-10-2026) until an artist delivers a clip: the scripted cutout path covers every scene, and video would add three native or immature dependencies (decoder, demuxer, Opus). When a clip arrives, first try converting it to a cutout or sprite sequence; otherwise build this WP with the stack in §1.0.
- WP12.5 One complete demo scene (briefing mission 1) with placeholder figures.
- WP12.6 Preview tool: reload scene live on save (for the artist).
- WP12.7-0 **Motion comic trial** (decision Tijmen, 10-12-2026, "Motion comic"): briefings become **motion comics**: realistically drawn still panels (real proportions and light, visible ink line and brush, a decolourised, gritty war-realism look, drawn, not a photograph and not a cartoon), delivered as layers with alpha and moved by the existing cutscene player (pans, zooms, parallax between the layers, dips between panels), with subtitles and voices. Not moving film and no video player (WP12.4 stays deferred). This WP is the **trial**: one briefing (F1-M01, three panels, Piper voices, `assets/scenes/f1_m01_motion_comic.ron`, the older cutout demo scene stays) so that Tijmen can judge the style before the other 19 are made. The trial's pictures are Canva AI pictures (Canva generate-image, 10-12-2026, owner's request "gebruik canva"; shipped under the Canva terms, licence not checked, owner's decision 11-12-2026), cut into layers by `tools/motion_comic/cut_layers.py`. Status: built, awaiting Tijmen's verdict (`tools/motion_comic/README.md` has the numbers and what is rough).
  - *Note 12-12-2026 (orchestrator, WP12.7-1, after Tijmen: "zoals afgesproken je doet zelf besluiten"): image budget and pipeline for the series.* No Git LFS: a briefing's layers stay in the repository, at most **6 MiB** per briefing (`assets/art/motion_comic/<briefing>/`), reached with PNG palette quantisation of the sets, saved back as 8-bit RGB; the engine has no WebP decoder (*the limit and its test were removed in WP12.8-7, the owner's decision of 15-12-2026*). The originals of **new** briefings are not committed but attached to a separate source release tagged `motion-comic-sources` (not a game release); F1-M01's stay in `assets/source/`. New panels are generated as figures alone on plain grey plus a figure-free set, so no inpainting is needed. The style of WP12.7-0 counts as approved. Details: `tools/motion_comic/README.md`.

### Phase 13 — Saving, loading, replays
- WP13.1 **[xhigh]** Serialize the full world state (including running commands, production, projectiles) — equal checksum after loading is the test.
  *WP13.1 split and decisions (orchestrator, 15-11-2026, from the design memo of `onderzoeker`): a save holds the dynamic state only, plus a rules digest; the host builds a fresh tick-0 world from the same match and assets and `World::restore(fresh, bytes)` fills it in (changed assets make an old save unloadable, a clean refusal until WP13.3). Format: our own little-endian integer writer and checking reader in `sf_math` (`ByteWriter`/`ByteReader`), no serde, no new dependency; `sf_sim` does no I/O. Guards: every save function destructures its struct without `..`, `restore(fresh, save(w)) == w` by `PartialEq`, and a resave is byte-equal. The command log goes into the save (WP13.1e), so a game continued from a save still gives a full replay. Split, in this order: **13.1a** `sf_sim` header, rules digest, core (entities, orders, queue, random streams, occupancy rebuild, checksum-history base, guards) with `Unsupported(section)` for the rest; **13.1b** pathing, flowfields, crowd, formations, turning (graphs rebuilt first; saved if `PartialEq` fails); **13.1c** weapons, projectiles, targeting, destruction, buildings, economy, production, power, repair, vision, outcome; **13.1d** `sf_ai` `AiState`, after 13.1a has merged, parallel with b/c; **13.1e** the container in `sf_headless`/`sf_game`, save/load every K ticks over the pinned scenarios, a pinned save hash, the sim-thread messages and file I/O, no UI. 13.1a took the crowd memory along (its whole state is an entity column that every unit changes in its first tick; `docs/rules/save.md`).*
  *WP13.1c split and 13.1h (orchestrator, 20-11-2026): 13.1c is split in **13.1c-1** weapons, projectiles, targeting, destruction and **13.1c-2** economy (ore, harvest, money), buildings (construction), production, power, repair/sell, vision, outcome; reason: 13.1b needed five review rounds, a smaller PR per round. **13.1h** (decision Tijmen 19-11-2026): save input hardened against hand-made save files. A restore point that only a hand-made file can reach (never a save the game writes) does not block a 13.1 PR; it is listed for 13.1h. First known item (review 5 of #148): `Route::restore` must refuse ticket 0 for a Wanted route and for an Active route that is not complete (one Corrupt case + mutation). From the pre-review sweep of #161 (WP13.1c-1): forged or removed rubble shifts the lag the epoch rule allows; a rubble wreck's `pos` is not tied to its anchor (`destruction.rs`, the wreck check); a projectile's and a wreck's owner and a projectile's heading are not checked; a tally at `u32::MAX` bypasses `check_kills`. 13.1h comes after 13.1e unless Tijmen says otherwise.*
  *WP13.1c-2 split once more (orchestrator, 21-11-2026): **13.1c-2** economy (ore, harvest, money), buildings (placement and construction), production, power; **13.1c-3** vision, the match outcome, repair/sell and every gate still left after 13.1c-2. Reason: 13.1b needed five review rounds; a PR per round stays reviewable.*
  *WP13.1c-3 split (orchestrator, 22-11-2026): **13.1c-3a** repair and sell, and the match outcome; **13.1c-3b** vision (the last gate). The world-and-AI round trip of the `ai_*` scenarios (all 15 have vision) belongs to **13.1e**, where the host saves world and AI together. Reason: vision is the only real design question, with expensive every-tick tests; 3a is small, and a PR per round stays reviewable.*
  *WP13.1c-3b (24-11-2026): vision is saved (section `V`: the stamps of the last pass with their disc flags, per player the explored words and the version; the rest rebuilt) and every vision rule is in the rules digest. No gate is left in the world save; the 15 `ai_*` scenarios' world saves, their world-and-AI round trip stays 13.1e, and so does resetting the host's fog caches on load.*
  *WP13.1e split (orchestrator, 26-11-2026, from the design memo of `onderzoeker`): **13.1e-1** the save file (container) in `sf_headless` and the headless round trip of world + AI over every CI scenario; **13.1e-2** the `sf_game` sim thread (`Msg::Save`, `spawn_restored`, the command log always on in a match); **13.1e-3** runner, file I/O, `--save-at`/`--load`, the host's view caches, docs. Proposals that hold unless Tijmen says otherwise: the generation check of remembered AI ids goes to 13.1h; only the match scene can save (13.1e-3); one tick of last-tick reports lost after a load is accepted and pinned as a named list; no UI.*
  *WP13.1e-1 (26-11-2026): done: the container `SFSG` version 1 (sections `I` `W` `A` `L` `H`, FNV-1a trailer, all-or-nothing load), one save point for world, AIs and log (`run::run_saving`), `Arrivals::skip_to`, `run::resume`, `run::replay_log`, a fresh world for recorded games; every CI scenario through save files every 97 ticks with world and AIs continuing to its pin (`docs/rules/save.md`, "The save file"). **Still open in 13.1e**: 13.1e-2 (sim thread: `Msg::Save`, `SaveParts`, `spawn_restored`, `record_commands` on in a match, the `--record` replay after a load) and 13.1e-3 (`match_scene` split, `Runner::load`, atomic file write, `--save-at`/`--load`, the view caches and announcer reset and pinned, the ghosts and camera in section `H` or documented as lost, refusals leaving the running game untouched).*
  *WP13.1e-2 (27-11-2026): done: the sim thread saves on `Msg::Save` between two steps (`SimHandle::save`, `request_save`, `SaveParts`, `SimSaveError`), `savefile::write_bytes` builds the file from the parts, the command log is on in every match (`SimConfig::saves`, `runner::scene_sim_config`; the sandbox, the crowd and `--replay` refuse a save), `SimHandle::spawn_restored` with the loaded log in front, `SimExit::checksums_start`, a game record resumed by the count of the save's log (`record::commands_after_save`). Measured: a save 118 us median, 626 us worst on `m1_duel`; the log 332 commands per hour there (`docs/rules/save.md`). **Still open in 13.1e**: 13.1e-3 (`match_scene` split, `Runner::load`, file writing, `--save-at`/`--load`, the runner's view caches and announcer, ghosts and camera in section `H`).*
  *WP13.1e-3 (28-11-2026): done, and with it **13.1e**: `sf_game --save-at TICK FILE` saves a match at the save point of that tick and plays on, `--load FILE` plays a match from its save (no UI); the file is written off the sim thread and atomically; section `H` (host version 2) holds the ghosts and the camera; the runner's view caches and the announcer start blank on a load; a refused load leaves the running game untouched (`docs/rules/save.md`, "Saving and loading in the game"). **Still open**: 13.1h (hand-made files, the generation check of remembered AI ids) and the UI WP (saving from a menu, file places and names).*
  *WP13.1h (29-11-2026): done: the 13.1h points in one table in `docs/rules/save.md` ("WP13.1h: hand-made files"); route ticket 0, future AI ids and a match path outside the assets refused; a seeded mutation sweep over real saves (each loaded mutant run, saved, reloaded and run again to the same checksum, with a time limit per mutant) found no failure. Nothing left for a 13.1h-2.*
  *WP13.1g (26-12-2026): a ghost's shape is saved in two bytes (host version 3; version 2 is refused, so saves, replay files and `last_match.sfsg` made before it no longer load), and the roster's 255-shape limit is gone, the style's `MAX_SHAPES` (1024) is the bound (`docs/rules/save.md`, "WP13.1g").*
- [x] WP13.2 Replays = start state + command log; playback at various speeds (13.2a, 13.2b, 13.2c done 11-12-2026; rewind is later).
  *WP13.2 split and decisions (orchestrator, 05-12-2026, from the design memo of `onderzoeker`; a proposal holds without Tijmen's answer): the save file (`.sfsg`) is the player's replay format; `--record` files stay a developer tool but go through the same exact feed; no rewind in 13.2. Split: **13.2a** the exact replay on the sim thread, no UI (`SimConfig::feed`, `savefile::read_log`, `--replay` of a save file or a record, the verdict `Proven`/`Diverged`/`Unverified`); **13.2b** speeds, step, jump, the HUD line, blocked input, the fog choice; **13.2c** `last_match.sfsg` and the menu entry, after WP13.3b.*
  *WP13.2a (05-12-2026): done: `sf_game --match --replay FILE` plays a save file or a record tick-exact from the match's start, without AIs; a save file is checked as a load checks it before any tick runs and proven against its stored checksum at its tick (`docs/rules/save.md` "WP13.2"). **Still open in 13.2**: 13.2b and 13.2c.*
  *WP13.2b (09-12-2026): done: speeds (0.5x to 8x and Max) on the sim thread, a held replay that steps one tick, jumps of 1 and 5 minutes, restart, the REPLAY line and the verdict on the screen, no order/build/production input in a replay, announcer quiet above 2x, the choice of whose fog is shown (including the whole map); the keys are in `input.ron` and the key list, the words in `menu_look.ron` (`docs/rules/save.md` "WP13.2", `docs/rules/menus.md` "Watching a replay"). **Still open in 13.2**: 13.2c (`last_match.sfsg`, the menu entry); no rewind.*
  *WP13.2c (11-12-2026): done, and with it **13.2** (replays; a rewind is not part of it): the first frame that shows a match result writes `saves/last_match.sfsg` once, through the writer thread, past the refusal that stops F5 and the autosave and never in a replay; no quick load takes it; the start menu has "Watch last game" (greyed out without the file) and every readable row of the load list has "Watch from start" (`Runner::watch`), the last match's row says "replay only" and refuses Load (`docs/rules/save.md` "WP13.2c", `docs/rules/menus.md`). Open: no rewind.*
- WP13.3 Quick save, autosave, version migration of save files.
  *Split (orchestrator, 02-12-2026): **13.3a** in-game quick save (F5), quick load (F9), a rotating autosave and two pause-menu entries, no change to the save format (`docs/rules/save.md` "WP13.3a"); **13.3b** a load list with names and dates, and version migration of old save files.*
  *WP13.3b split (orchestrator, 08-12-2026, from the design memo of `onderzoeker`): **13.3b-1** the load list (`Screen::Saves`, rows from `read_header`, Load, Delete, sorting), F9 only within the running match, the slot tie-break by the header's tick and two small #188 review points, no format change; **13.3b-2 [xhigh]** version migration `v(n) -> v(n+1)` in `sf_sim` (`save/migrate.rs`) where a step is format-only, a v6 fixture, the version words in the list, after 10.2c; **13.3b-3** the file write on a writer thread instead of the render thread. 13.3b-1 done 08-12-2026 (`docs/rules/save.md` "WP13.3b-1", `docs/rules/menus.md` "The load list"). 13.3b-3 done 11-12-2026 (#200): one writer thread owned by the runner, a write in flight counts as "a save is being made", a second save in flight is queued, joined at a scene change and at exit, plus three nits of #195 (autosave tie by slot index, the delete wording, the measuring conditions of the list cost); `docs/rules/save.md` "WP13.3b-3". 13.3b-2 (migration): see the next note.*
  *WP13.3b-2 (11-12-2026): done: `sf_sim::save::migrate` brings a world save of format 6 to format 7 (version word, section count 15 -> 16, the empty `T` appended), `OLDEST_FORMAT` = 6; `World::restore` still reads 7 only. The container accepts world formats 6..=7, keeps the file's own number in `Header`, checks it against the world header and migrates `W` before the restore; the file is never rewritten, the next save writes format 7. v6 saves load again from the list and with F9; below 6 "older version", above 7 "newer version". Policy: every format bump writes its step with proof or declares "no step: refused" (`docs/rules/save.md` "Migration"). No pin moved.*
  *WP13.3c (23-12-2026): saves are queued in the order they were asked for, whichever answer comes first (`docs/rules/save.md` "WP13.3b-3").*

### Phase 14 — Multiplayer (optional, after M2; **parked** by decision Tijmen 22-10-2026)
- WP14.1 **[xhigh]** Deterministic lockstep over UDP (or QUIC), command delay, ping-compensated.
- WP14.2 Desync detection via checksums + automatic dump.
- WP14.3 Lobby, direct connection, later a small relay server.

### Phase 15 — Content and balance
- Two factions with ~12 units and ~14 buildings each, own character (not a copy of Allies/Soviets).
- 8–12 skirmish maps, campaign of 10 missions per faction.
  - WP15.1a done (12-2026): the second map `m2` (112 x 112, point symmetric, river with two bridges) with `m2_ai` and `m2_duel`, measured in `docs/rules/match.md` "The map m2". Choosing a map in the menu is a later WP15.1b.
  - WP15.1b-1 (12-2026): the maps `m3` (open), `m4` (ridges, three passes) and `m5` (river delta) with their `_ai` and `_duel` matches, measured in `docs/rules/maps.md`; `m5` accepted just outside the fairness target; all three to be measured again once props stand on them.
  - WP15.1b-2 (12-2026): the player chooses a map in the menu (`assets/skirmish/*.ron`, five maps).
  - WP15.1c (12-2026): natural outlines for `m3` to `m5`, `gen_map_props` mirrors; `m3` and `m4` meet the fairness target on a fresh seed, `m5` does not (61.2 % for site 0 on its last fresh seed, 55.5 % over four runs, `docs/rules/maps.md`); accepted as it stands, evening it out is a package of its own. The props of WP11.14g stand on `m1` and `m2` only; `m3` to `m5` have none.
  - WP15.1d (12-2026): the large maps `m6` (open land) and `m7` (wide river), 224 x 224, with their matches and listings (`docs/rules/maps.md`). *The numbers that follow are from before WP9.7a; `m6` has a new layout since WP15.1e, see there.* Site 0 share on fresh seeds: `m6` 52.9 % (5.5 % undecided), `m7` 53.8 % over two (55.6 % and 52.0 %; 1.5 % undecided). On `m6` 26 of 800 games stood still, 25 of them because both computer players were bankrupt: a gap of the computer player, open.
  - WP15.1e (12-2026): `m6` searched again with the computer player of WP9.7a: 48.8 % for site 0 over 800 fresh games, 4.6 % undecided (12.1 % before). Only the outlines changed. Measure again once the props stand on it.
  - WP15.1f (12-2026): `m2` even between its start sites: one ore field of each base moved two cells, 53.5 % for the north-west over 800 fresh games with the props (70.6 % before), 6.6 % undecided (`docs/rules/match.md` "The map m2").
  - WP15.1g (12-2026): `m4` measured again: 53.9 % for the south start over 800 fresh games, 1.9 % undecided, inside the target, map unchanged (`docs/rules/maps.md`). The lean of `m2` without its props (61.8 %) looked into, not repaired: the computer does not build the same base on the two sites (`docs/rules/match.md` "Why the bare map leans").
  - WP15.1h (12-2026): trees, farms, hedges and rocks on `m3`, `m4`, `m5` and `m7`; `m6` stays bare (60.0 % for one site with props). `m3` is outside the fairness target with props (42.6 %), accepted for now (`docs/rules/maps.md` "With props"). Open: the first view of `m3` is nearly bare.
- Balance rounds with headless AI tournaments + own play sessions.
  - WP15.2a Refinery storage 2000 to 4000 and the defence cutoff from any shortage to 700 permille power (decisions Tijmen 18-12-2026; data edits plus re-pins). Planned, no branch yet.
  - WP15.2b Economy probe (headless) and a budget doc, run before and after WP15.2a; the ore amount is decided from its two tables. The probe and its page are merged (#417, `docs/rules/economy.md` "Economy probe"); its before and after tables are still pending measurement.

**Milestone M2 — playable alpha:** skirmish against AI on all maps, first 3 campaign missions with cartoon briefings.

### Phase 16 — Polish and release
- Hit the performance budget (§2.4), crash reporting, installer, itch.io/Steam, trailer.

---

## 4. Dependencies

```
F0 ─ F1 ═ M0 ─ F2 ─ F3 ─ F4 ─ F5 ─┬─ F6 ─ F7 ═ M1 ─┬─ F8 ─ F9 ─ F10 ─ F15 ═ M2 ─ F16   (F14 parked, 22-10-2026)
                                  │                └─ F13
F1 ─────── F12 (player can run in parallel from F1; demo scene after F3)
F1 ─────── F11 (UI components in parallel as soon as the relevant system exists)
```

Parallel possible (each in its own git worktree): F12 alongside F4–F7; UI WPs
alongside the system they belong to; editor (WP10.4) alongside F8–F9.

---

## 5. Quality rules (apply to every WP)

1. No world mutation outside the sim tick. UI issues commands.
2. No `f32`/`f64` in `sf_sim`, `sf_math` or `sf_ai`; only `sf_math` types (`sf_math` keeps one float file at the render boundary, `render_bridge.rs`). No clock and no I/O in `sf_sim` or `sf_ai`. CI checks this with a lint (`scripts/check-sim-determinism.sh`; the clock and I/O patterns cover `sf_ai` today, `sf_sim` with WP0.15).
3. No `HashMap` iteration order in the sim, `sf_math` or `sf_ai` (not deterministic) — `BTreeMap` or sorted vectors; the same script rejects `HashMap`/`HashSet` there.
4. Every gameplay WP delivers a headless scenario that pins down the behavior (checksum regression).
5. Every visual WP delivers a screenshot test or a recorded short clip.
6. Game data in RON, not in code; adding a new unit = no Rust change. Tests pin shipped numbers with literals; that is not a game-code change.
7. Document every non-obvious game rule in `docs/rules/`.

---

## 6. Dangers and how to catch them

| Risk | Consequence | Countermeasure |
|---|---|---|
| Determinism leaks (float, hash order, threads) | Replays/multiplayer broken, discovered only late | From F0 checksum tests on Linux and Windows in CI |
| Pathfinding with many units | Hangs, slow | Flowfields + headless stress tests from F4 |
| Zoom breaks performance | Stuttering when zoomed out | LOD/instancing/icons in the engine (F1), fps benchmark from M0, re-run on the laptop as M0b (after WP2.4) and M0c (after WP5.6b) |
| Art is missing | Game keeps looking "programmer-made" | Decide early who makes models and cartoons (§10) |
| Agents diverge | Inconsistent code | Fixed conventions in `CLAUDE.md`, review gate per phase (§12) |
| Legal | Trademark/GPL | Clean-room, own name and content (B5) |
| Scope | Never finished | M1 is the first real decision point; only then expand |

---

## 9. Cutscenes as cartoon

**Choice:** scripted 2D cutout animation in the engine (like South Park / Rive /
Spine style), with video as fallback.

**Why not video alone:** video is large (hundreds of MB), fixed at one
resolution, and every text change or translation means re-rendering.
Scripted scenes are kilobytes plus the drawings, razor-sharp at 4K, and
dialogue/lip-sync can differ per language.

**Pipeline:**
1. Script and storyboard (text + sketches per shot).
2. Artist delivers characters as separate parts (head, eyes, mouths, arms…) as PNG or SVG, plus backgrounds.
3. Voice recording per line (WAV).
4. Rhubarb extracts mouth shapes from each line.
5. Scene RON describes the timeline: who stands where, which pose, camera movement, which line.
6. Player shows it in the engine; preview tool lets the maker adjust live.

**Style:** clear cartoon with thick lines and flat colors — matches
the low-poly 3D world and is feasible with cutout animation.

**Honestly:** agents build the player, the format and the tooling. The drawings,
voices and direction must come from a human or a licensed generative tool.
Placeholders (geometric figures) keep the work going in the meantime.

---

## 10. Assets: who makes what

| Asset | v0 (agents) | Real |
|---|---|---|
| 3D models | primitives (cube/cylinder) in faction color | Blender, artist, or CC0 packs (Kenney, Quaternius) as an interim step |
| Terrain textures | procedural | CC0 (ambientCG, Poly Haven) |
| Effects | own GPU particles | same, tuned |
| Sound | CC0 (freesound) or Pixabay sounds (Pixabay Content License); record license, source URL and creator per file. No rips from Red Alert or other games in the repo, even if they are on Pixabay. Exception: original Red Alert audio via the runtime loader (B11, WP11.7), read from the player's own files | own recordings/purchase |
| Voices | text-to-speech placeholder. Exception: original Red Alert voice lines via the runtime loader (B11, WP11.7), read from the player's own files | voice actors |
| Music | silence/CC0. Exception: original Red Alert music via the runtime loader (B11, WP11.4), read from the player's own files | composer |
| Cartoons | geometric figures | artist |

Record the license per asset in `assets/LICENSES.md` — from the first file onward.

---

## 12. Execution with agents

### 12.1 Agent type
The agent files in the repo (`.claude/agents/*.md`, they travel to every environment) and `docs/conventions.md` §3 are the source for what each agent does: its instructions, done-checklist and tools. The model and effort are set per call by the orchestrator (the Agent tool's per-call `model` and `effort`); the rule in force (decision Tijmen 18-12-2026):

- **Build:** `.claude/agents/bouwer-sonnet.md` builds one work package in its own git worktree/branch and opens a PR, on Opus at effort medium. The **[xhigh]** marks in §3 still flag the hard ones (determinism, simulation core, terrain LOD seams, picking/LOD, pathfinding, AI, full-state serialization, lockstep).
- **Fix round:** `.claude/agents/bouwer-opus-low.md` fixes the findings after `CHANGES REQUESTED` on the WP's existing branch and PR, on Opus at effort medium.
- **Plans and checks:** `.claude/agents/onderzoeker.md`, read-only, on Opus at effort high: writes the build plan before a WP starts, checks the outcome (the sweep before the first review, §12.2) and writes the fix plan for a fix round; also research questions (crates, APIs, algorithms, asset licenses).
- **Review:** `.claude/agents/reviewer.md`, read-only, on Opus at effort high: the review gate per PR (§12.2 step 4).

The supporting agents have no edit, commit or push rights. The model lines in the agent files' headers, in `docs/conventions.md` §3 and in `CLAUDE.md` are brought in line with this rule in a separate PR (WP0.107) that Tijmen reads himself.

History: Sonnet medium/xhigh from 14-10-2026, `reviewer` on Opus medium and `onderzoeker` on Opus low from the same day; Opus low/medium, then Sonnet high, on 17-10-2026; fix rounds changed 21-10-2026; build on Sonnet medium with the done-checklist and fix rounds on Opus low 24-10-2026; [xhigh] WPs on Opus low 25-10-2026; `bouwer-opus-medium` renamed `bouwer-opus-low` 14-11-2026; the rule above 18-12-2026.

### 12.2 Workflow per work package
1. Orchestrator (main session) starts an agent with: WP number, the acceptance criteria from this plan, relevant `docs/`.
2. Agent works on branch `wp/<number>-<name>`, writes tests first where possible, runs `cargo fmt`, `clippy -D warnings`, `python -I scripts/pick_tests.py --run` with `--also` for the WP's targets, headless scenarios; never `cargo test --workspace` (the cargo commands go through `scripts/cargo-slot.sh`, `docs/conventions.md` §10).
3. Agent opens a PR with: what was done, how it was tested, what was deliberately not done. Before its first review every PR gets a read-only sweep by `onderzoeker` (§12.1): every rule the PR changes, every place that uses it and whether a test pins it, claims without proof, likely review findings. Concrete defects go back to the builder before the review; the rest goes into the reviewer's brief (decision Tijmen 11-11-2026).
4. Review gate: the `reviewer` agent checks out the PR, runs the checks itself, assesses it against the WP's acceptance criteria, §5 and §12.4, and posts `APPROVE` or `CHANGES REQUESTED` as a PR comment. The orchestrator merges only after `APPROVE`; on `CHANGES REQUESTED` a fix round of `bouwer-opus-low` (§12.1) fixes the findings on the same branch and the reviewer reviews again.
5. After each phase: short playable build + report in `docs/progress.md`.

### 12.3 Parallelism
At most two builders on the laptop and one agent that does not load it (read-only or cloud), decision Tijmen 17-12-2026 (was 3-4, 5 at most, 22-10-2026), only on WPs without overlap in crates (see §4).
Work packages that change `sf_sim` (and with it the shared `crates/sf_sim/src/checksum.rs`, `crates/sf_sim/src/world.rs`, `crates/sf_sim/src/lib.rs` and the
scenario lists in `.github/workflows/ci.yml` and `tools/sf_headless/tests/pinned.rs`) are built one after another, not in parallel; the other slots go to work in other crates, reviews
and research (decision Tijmen 27-10-2026: on 27-10 four merge rounds between parallel sf_sim WPs cost about 380k tokens).
Conflicts in `Cargo.lock`/shared types are resolved by the orchestrator.

### 12.4 What an agent does not do
- No change to sim determinism rules without approval.
- No new dependency without motivation in the PR.
- No assets without a license line.
- Never original Red Alert files (`.mix`, `.aud`, `.vqa`, extracted WAVs) in the repo, a release or a CI artifact (B11).

---

## 13. Build environment

The project lives **only on GitHub**; nothing goes on the home server
(live services, no GPU, too little RAM).

- **Builds run on the laptop** in slots: every builder runs its cargo commands through
  `scripts/cargo-slot.sh` (one target directory per slot, `docs/conventions.md` §10), at most
  two builders at a time (§12.3). Cloud agents (Claude Code remote, linked to the GitHub repo)
  take work that does not load the laptop.
- **GitHub Actions** (fmt, clippy, the determinism lint, tests, determinism checksums, screenshot
  tests via Mesa lavapipe and WARP): a PR runs lint and the workspace tests on Linux; a push to a
  join or to main runs them on Linux and Windows; the headless scenarios and the checksum
  comparison run on both systems for every PR. CI uploads the smoke screenshots and the benchmark
  JSON as artifacts, and the headless logs; no playable build per PR.
- **Session's cloud container**: Rust (stable) and Mesa lavapipe (software Vulkan, no GPU) are present — enough for building, tests, headless and screenshot tests, **not** for fps measurements.
- **Laptop (Windows, NVIDIA GTX 1650)** for playing and reviewing, and the reference machine for the fps requirement of M0; possibly also as
  build machine for agents when visual work has to happen locally.
- **Dev opt-level 1 (WP0.9, 16-12-2026).** `[profile.dev] opt-level = 1` in the root `Cargo.toml`: `save_economy` runs 171 s instead of 1315 s (build 40 s instead of 29 s; opt-level 2 gave 181 s). Debug assertions and overflow checks stay on. sccache in the cloud environment is set up outside the repo. Side effect: `tools/sf_headless/tests/small_stack.rs` (the Windows stack guard of #207) no longer fails when the `scenario::then` boxing is undone, because opt-level 1 merges the stack slots (shown with a scratch `#[inline(always)]`: opt 1 passes, opt 0 overflows), so the guard is weaker; the real risk is lower since no build runs at opt 0. Run it with `CARGO_PROFILE_DEV_OPT_LEVEL=0` when touching the world builders.

## 14. First steps

1. Link cloud agents to the GitHub repo (§13).
2. Confirm decisions B1–B7.
3. Agent type `bouwer-sonnet` active (Sonnet 5; effort high from 17-10-2026, medium since 24-10-2026), start phase 0 (WP0.1 through WP0.3), then phase 1 (engine).
4. At M0 (engine demo): benchmark on the laptop, view the zoom and tune the camera sensitivity together. Only then phase 2. (22-10-2026: the benchmark is met; the zoom look and camera sensitivity are still to be judged by Tijmen, and phase 2 goes ahead meanwhile, see `docs/progress.md`.)
