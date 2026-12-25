# Hot-reload of look files (WP1.17)

**Debug builds only.** Release builds contain no file watcher and read all looks from their compiled-in (`embedded()`) text.

When a `.ron` file directly under `assets/config/` changes in a debug build, the engine watcher (`sf_engine::assets::HotReload`) debounces bursts of events with a 300 ms quiet window (`QUIET_MS = 300`) and delivers the path to `sf_game::look_reload::route_for`.

Under `--shots` and `--bench`, `look_reload::watch_allowed(shots, bench)` returns `false`, so neither the RON watcher nor the `scene.wgsl` shader watcher is started.

A refused file (parse or validation error) keeps the previous look in memory and prints the loader's reason to stderr.

## Route table

### Reloaded files (14 look files + 4 config files)

| File | Action |
|---|---|
| `grade_look.ron` | Reloads colour grade presets via `GradeState::reload` |
| `light_look.ron` | Reloads light presets via `LightState::reload` (re-pushes lighting, haze colours, bloom light, sun shadow, and linked grade unless `--grade` pinned it) |
| `haze_look.ron` | Reloads distance haze via `Renderer::set_haze` (`Renderer` keeps `haze_light`; `--haze off` wins) |
| `bloom_look.ron` | Reloads bloom via `Renderer::set_bloom`, re-pushes `set_bloom_light` (`--bloom off` wins) |
| `ao_look.ron` | Reloads ambient occlusion via `Renderer::set_ao` (`--ao off` wins) |
| `smoke_look.ron` | Reloads soft smoke flipbook and updates `FxPlayer::set_soft_smoke` (`--smoke off` wins) |
| `decal_look.ron` | Reloads decal atlas and creates a new `DecalFeed` (`--decals off` wins). **Ground decals are cleared on reload.** |
| `surface_look.ron` | Reloads surface look via `Renderer::set_surface_look` (`--surface off` wins). **Note:** `enabled` only affects models loaded later. |
| `foliage_look.ron` | Reloads foliage look via `Renderer::set_foliage_look` |
| `shadow_look.ron` | Reloads shadow look via `Renderer::set_shadow_look` |
| `debug_look.ron` | Reloads the debug gizmo lines' limits and colours (WP1.18, `debug_gizmos.md`); read fresh every frame by `debug_gizmos::fill`, nothing pushed to the renderer on reload itself |
| `effects.ron` | Parses the whole file and reloads **only the `dust` block** via `FxPlayer::set_dust`; `limits` and the particle pool are untouched |
| `hud_material.ron` | Reloads the paint, frames and inks of the HUD via `hud_material::reload` (WP11.17m-2); the HUD reads them anew every frame |
| `ground_dress.ron` | Places the rock outcrops anew via `DressBook::replace` (WP11.20d-2, `ground_dress.md`; `--dress off` wins) |
| `radar_look.ron` | Reloads the map of the HUD via `radar_look::reload` (WP11.17m-3); the next frame paints the picture anew |
| `units.ron` | Existing `reload_style` path |
| `ui.ron` | Existing `hud.reload_config` path |
| `input.ron` | Existing `sf_engine` bindings reload + `reload_shipped_keys` path |

### Restart needed (13 look files)

Editing one of these prints `restart needed: <path> (<reason>)`:

| File | Reason |
|---|---|
| `anim_look.ron` | Animation book is built once at start; reloading may reset clip state |
| `fog_look.ron` | Fog parameters are baked into the fog renderer at start |
| `match_look.ron` | Match result banner look is built once at start |
| `menu_look.ron` | Menu layout is built once at start |
| `mission_look.ron` | Mission message panel look is built once at start |
| `money_look.ron` | Economy HUD settings are built once at start |
| `production_look.ron` | Production sidebar settings are built once at start |
| `repair_look.ron` | Repair overlay settings are built once at start |
| `selection_look.ron` | The rings of the selection are painted into the UI atlas once at start |
| `storage_look.ron` | Storage indicator settings are built once at start |
| `terrain_look.ron` | Terrain look is baked into the terrain pipeline and textures at start |
| `vehicle_look.ron` | Vehicle tuning is baked into the instancer and model setup at start |
| `vision_look.ron` | Vision overlay settings are built once at start |

### Never routed

Simulation, map and scenario files are never routed:
`unit_defs.ron`, `weapon_defs.ron`, `unit_classes.ron`, `sim.ron`, `terrain_types.ron`, and everything under `assets/maps/` and `assets/scenarios/`.

## Shader reload

`Renderer::render_with` calls `poll_shader_reload()` every frame in debug builds (pinned by `sf_render/gpu::screenshot::a_frame_polls_the_watched_shader`). The watcher is only started when `watch_allowed(shots, bench)` is true.

## Known gaps

- On Windows, an editor save that emits neither `Create` nor `Modify` events will not trigger the watcher.
- Reloading `decal_look.ron` clears existing ground decals.
- `surface_look.ron`'s `enabled` field only controls detail image upload for models loaded after the reload.
- Textures, GLB files, `models.ron`, and WGSL files other than `scene.wgsl` are not hot-reloaded.
