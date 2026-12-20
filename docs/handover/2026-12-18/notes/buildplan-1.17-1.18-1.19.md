# Build plans WP1.17, WP1.18, WP1.19 (Fable low, 20-12-2026)

Read-only work; no file written, no cargo run. All line numbers are `origin/main` at 90667d14. The research (`docs/handover/2026-12-18/notes/ideas-bevy.md`, on `origin/wp/0.111-quick-wins-brief`) was checked claim by claim; it is wrong in three places that change the plans.

## Where the research is wrong

| Claim in `ideas-bevy.md` | What the code says | Effect on the plan |
|---|---|---|
| "The game never calls `poll_shader_reload`, so shader reload is dead" (line 9) | Wrong. `Renderer::render_with` calls it every frame (`crates/sf_render/src/renderer.rs:1729`), and the game draws through `render_with` (`crates/sf_game/src/hud.rs:714`). | Nothing to fix. What is missing: no test pins line 1729 (the GPU test calls the poll directly, `crates/sf_render/tests/gpu/screenshot.rs:272-293`), and the watch is set up under `--shots` and `--bench` too (`crates/sf_game/src/runner.rs:3873`, unconditional). WP1.17 pins and guards it. The HANDOVER row and the PR text must not say "fixes a dead poll". |
| "about 10 look files" | There are 22 `assets/config/*_look.ron` files. | The route test must classify all 22: 10 reload, 12 "restart needed". |
| "contact radius may need a new snapshot field" | Not needed. `UnitStats.size` is the body diameter in cells (`crates/sf_sim/src/units.rs:83`), and `SimSnapshot::stats_for` hands it out (`crates/sf_game/src/sim_snapshot.rs:1030`). | WP1.18 leaves `sf_sim` and the snapshot alone. |

Confirmed as written: the `notify` watcher has no debounce and filters on `.ron` (`crates/sf_engine/src/assets.rs:108-123`); it starts in every debug run (`crates/sf_engine/src/app.rs:471-480`); grade and light have their own 250 ms mtime pollers (`grade_state.rs:14, 32-62, 141`; `light_state.rs:102-115`; polled at `runner.rs:2758, 2776`); haze, bloom, AO, decal and smoke start from `embedded()` (`runner.rs:3822-3845, 3042, 3061`); `STAMPS = 10` with out-of-order marks 4, 6, 5, 7, 8, 2, 3 (`gpu_timer.rs:41`, `renderer.rs:3196-3273`); GPU timing runs only while F1 is open (`runner.rs:4187-4191`); no pipeline uses a line topology.

## Order and shared files

Order: **1.17 → (11.11q0) → 1.18 → 1.19**. Never two at once; each rebases on the one before.

| File | 1.17 | 1.18 | 1.19 |
|---|---|---|---|
| `crates/sf_render/src/renderer.rs` | test hook only (poll stays at 1729) | field, `build`, `set_msaa` closure 1336-1402, `draw` after 3189, `DrawStats`, `DrawGroup` | `render_with` 1768-1801, `draw` marks 2862-3273, `take_gpu_*` 1074-1093 |
| `crates/sf_game/src/runner.rs` | 2752-2787, 3038-3076, 3822-3876, 4344-4357 | panel data 2570-2590, gizmo fill before `hud.draw` 4194 | 4187-4191, 2580 |
| `crates/sf_game/src/debug_ui.rs` | none | `PanelState` 152-200, `view_toggles` 517-581 | `PanelData` 100-102, `frame_time` 248-266 |
| `crates/sf_game/src/look_reload.rs` (new in 1.17) | creates | adds the `debug_look.ron` route | none |
| `assets/config/debug_look.ron`, `crates/sf_data/src/debug_look.rs` (new in 1.18) | none | creates, block `gizmos` | adds block `timing` |
| `scripts/test-tiers.tsv`, `docs/progress.md`, `assets/LICENSES.md`, `docs/architecture.md` §12, `docs/rules/README.md`, `PLAN.md` phase 1 | append | append | append |

1.18 before 1.19 because 1.19 rewrites the marks in `draw`, and the gizmo draw must already sit inside the scene span.

---

# Build plan WP1.17 look-hot-reload

Branch `wp/1.17-look-hot-reload`, 6 h, Opus medium.

## Goal and scope

- **Goal:** in a debug build, saving a look file changes the running picture within about half a second. One route table in `sf_game` decides what each file does. A refused file keeps the old look and prints the loader's reason.
- **Out of scope:** textures, GLB and `models.ron`; the 14 other WGSL files; release builds; any file read through `sf_bridge`; `sf_sim`.

## What exists today

| Fact | Where |
|---|---|
| `notify` watcher, debug only, `.ron` filter, no debounce | `crates/sf_engine/src/assets.rs:76-123` |
| Started in `resumed` for every debug run; events go to `App::on_asset_changed` | `crates/sf_engine/src/app.rs:384-404, 471-480` |
| `EngineConfig` has no hot-reload switch | `app.rs:23-46`; built at `crates/sf_game/src/lib.rs:282-287` |
| Game routing: audio, `units.ron`, `ui.ron`, `input.ron` | `runner.rs:4344-4357, 3277-3307` |
| Grade and light pollers and their apply path | `grade_state.rs:32-62, 131-154`; `light_state.rs:102-127`; `runner.rs:2752-2787, 3869-3872` |
| Shader watch set up without a guard; polled in `render_with`; `render_to_image_with` does not poll | `runner.rs:3873-3876`; `renderer.rs:1673-1703, 1729, 1836-1849` |
| Looks read from compiled-in text at start | `runner.rs:3042, 3061, 3073, 3822, 3831, 3839` |
| Setters that rebuild GPU objects | `renderer.rs:1423` (`set_ao`), `1446` (`set_haze`), `1508` (`set_bloom`), `1603` (`set_foliage_look`), `1623` (`set_surface_look`), `2146`, `2209`; `instancing.rs:~858` (`set_shadow_look`) |
| `set_surface_look`: `enabled` only affects models loaded later | `renderer.rs:1619-1626` |
| `FxPlayer` has no way to swap its effects; `set_soft_smoke` clears the puffs | `crates/sf_game/src/fx.rs:355-412` |
| "Bad file keeps the old one" already tested for grade | `grade_state.rs:222-243` |
| Docs that say "no hot reload" | `docs/rules/effects.md:364`, `docs/architecture.md:660`, `docs/rules/grade_look.md:114` |

## Route table (the builder does not choose)

Only files directly under `<assets>/config/` are routed. Anything else returns no route.

| Route | Files |
|---|---|
| Reload | `grade_look`, `light_look`, `haze_look`, `bloom_look`, `ao_look`, `smoke_look`, `decal_look`, `surface_look`, `foliage_look`, `shadow_look`, plus `effects.ron` (dust block only), `units.ron`, `ui.ron`, `input.ron` (the last three keep today's code) |
| Restart needed (with a one-line reason each) | `anim_look`, `fog_look`, `match_look`, `menu_look`, `mission_look`, `money_look`, `production_look`, `repair_look`, `storage_look`, `terrain_look`, `vehicle_look`, `vision_look` |
| Never (no entry; a test names them) | `unit_defs`, `weapon_defs`, `unit_classes`, `sim`, `terrain_types`, everything under `assets/maps/` and `assets/scenarios/` |

Dependants, written by hand: light → lighting, haze colours, bloom light, sun shadow, grade (today's path at `runner.rs:2784-2787`). Haze → re-push `set_haze_light`. Bloom → re-push `set_bloom_light`. Smoke → flipbook, `fx.set_soft_smoke`. Decal → atlas and a new `DecalFeed` (decals on the ground are lost; say so in the doc).

## Steps

| # | h | What | Files | Tests |
|---|---|---|---|---|
| S0 | 0.25 | Branch from `origin/main`. Read `renderer.rs:1446-1492` and `set_terrain` (2618) to learn which setter rebuilds which. | - | - |
| S1 | 1.0 | Engine: `EngineConfig.hot_reload: bool` (default true). Extract `fn start_hot_reload(&EngineConfig, &Path) -> Option<HotReload>` from `app.rs:471-480`. Add a pure `Debounce` in `assets.rs`: `note(path, now_ms)`, `ready(now_ms) -> Vec<PathBuf>`; a path is delivered after 300 ms without a new event. `QUIET_MS` is an engine constant with a comment (a tool timing, not a look). `HotReload::poll` feeds it. | `crates/sf_engine/src/assets.rs`, `app.rs` | `a_burst_of_events_is_delivered_once_after_the_quiet_time`; `a_file_still_changing_is_held_back`; `hot_reload_off_starts_no_watcher` (false → `None`; true on a temp dir → `Some`) |
| S2 | 1.25 | New `crates/sf_game/src/look_reload.rs`: `enum Route { Reload(Target), Restart(&'static str) }`, `const ROUTES: &[(&str, Route)]`, `route_for(assets_root, path) -> Option<&Route>`, `watch_allowed(shots: bool, bench: bool) -> bool`. `struct Looks` holding haze, bloom, AO, smoke, decal, surface, foliage, shadow and dust; `Looks::take(&mut self, Target, text) -> Result<Change, String>` parses first and assigns only on `Ok`. | `look_reload.rs`, `lib.rs` | `every_look_file_has_a_route_or_a_restart_entry` (lists the folder on disk; also every `ROUTES` name exists); `the_reloading_files_are_exactly_these` (literal list); `sim_files_are_never_routed`; `a_file_outside_config_is_never_routed`; `a_refused_file_keeps_the_old_look` (each target: shipped text with one value out of range → `Err`, state equal to before); `a_good_file_replaces_only_its_own_look`; `no_watcher_under_shots_or_bench` |
| S3 | 1.5 | Wire it. `lib.rs:282`: `hot_reload: watch_allowed(..)`. `on_asset_changed` looks up the route: Reload → push the target to `self.pending_looks`; Restart → print "restart needed: reason". Apply pending targets where the pollers ran (`runner.rs:2752-2787`) through `look_reload::apply_to_renderer(change, &mut Renderer, &LightState, &Options)`; grade and light set `grade_changed` / `light_changed` so today's push code is reused. `--haze off`, `--bloom off`, `--ao off`, `--smoke off`, `--decals off`, `--surface off` still win. Startup (`3822-3845`, `3042`, `3061`) reads from `Looks` (still embedded). Remove `Watch`, `GradeState::watch/poll_reload`, `LightState::watch/poll_reload`, `WATCH_INTERVAL` and the calls at `3869-3872`. | `runner.rs`, `grade_state.rs`, `light_state.rs`, `look_reload.rs` | existing `a_reloaded_file_keeps_the_chosen_preset_and_a_bad_one_keeps_the_old_presets` stays unchanged; the light tests in `light_state/tests.rs` that use `reload` stay |
| S4 | 0.5 | `FxPlayer::set_dust(&Effects)`: takes only the `dust` block and rebuilds the dust tables with the constructor `fx/dust.rs:49` uses. The route parses the whole file with `Effects::from_ron` and prints "only the dust block reloads". | `fx.rs`, `fx/dust.rs` | `the_dust_block_reloads_and_the_rest_of_effects_stays` (dust `max_px` changes; `limits()` and the particle pool do not) |
| S5 | 0.5 | Shader: keep `renderer.rs:1729`. Guard `watch_shader_file` (`runner.rs:3873`) with `watch_allowed`. | `runner.rs`, `crates/sf_render/tests/gpu/screenshot.rs` | `a_frame_polls_the_watched_shader` (debug only): watch with `Duration::ZERO`, write the magenta shader, call `r.render()` only, then `render_to_image()` differs from the original |
| S6 | 0.5 | Equivalence test, new module `crates/sf_game/tests/gpu/look_reload.rs`: renderer A starts with look X and takes Y through `apply_to_renderer`, AO, haze and bloom all on, MSAA 4; renderer B starts with Y. Pictures equal bit for bit, once each for haze, bloom and AO. | as named, `tests/gpu/main.rs`, `scripts/test-tiers.tsv` | `a_reloaded_look_draws_as_a_fresh_start_does` |
| S7 | 0.5 | Docs, mutations, PR. | docs | - |

## Mutations

| Mutation | Test that must fail |
|---|---|
| Remove `renderer.rs:1729` | `a_frame_polls_the_watched_shader` |
| `Looks::take` assigns before the parse result is checked | `a_refused_file_keeps_the_old_look` |
| Add `sim.ron` to `ROUTES` | `sim_files_are_never_routed` and `the_reloading_files_are_exactly_these` |
| Drop `foliage_look.ron` from `ROUTES` | `every_look_file_has_a_route_or_a_restart_entry` |
| `watch_allowed` returns true | `no_watcher_under_shots_or_bench` |
| `QUIET_MS = 0` | `a_burst_of_events_is_delivered_once_after_the_quiet_time` |
| Skip the `set_haze_light` re-push after `set_haze` | `a_reloaded_look_draws_as_a_fresh_start_does` (if it passes anyway, report that and drop the re-push) |

## Goldens and pins

None may move. Startup and every test keep `embedded()`. No `.expected` file, no `sf_sim` pin, no GPU golden.

## Docs and table rows

- New `docs/rules/hot_reload.md`: the route table, the 12 restart entries with reasons, the never list, debounce, what a decal reload loses, the surface `enabled` limit, "debug builds only".
- Change `docs/rules/effects.md:364`, `docs/rules/grade_look.md:114`, `docs/architecture.md:660`, `docs/rules/README.md` index, `docs/progress.md`, one row in `PLAN.md` phase 1.
- `scripts/test-tiers.tsv`: `sf_game	gpu::look_reload	gpu	-	-`.

## Commands (slot as given by the orchestrator)

```
scripts/cargo-slot.sh a fmt -p sf_engine -p sf_render -p sf_game -- --check
scripts/cargo-slot.sh a clippy -j 2 -p sf_engine -p sf_render -p sf_game -p sf_cutscene -p sf_demo -p sf_editor --all-targets -- -D warnings
python -I scripts/pick_tests.py --base origin/main --run --slot a --also sf_render/gpu::screenshot --also sf_game/gpu::look_reload --also sf_render/gpu::haze_gpu --also sf_render/gpu::bloom_gpu --also sf_render/gpu::ao_gpu
python -I scripts/pick_tests.py --check
```

## Pictures

None; nothing the player sees changes. Say so under checklist line 9.

## Risks and decisions

| # | Question | Recommendation |
|---|---|---|
| D1 | The HANDOVER row lists `anim_look.ron` as reloaded. `anim_book::new_book` builds the book from the embedded look (`anim_book.rs:82-93`); a swap may reset per-unit clip state. | "Restart needed" in this package. Move it to Reload only if `AnimBook` can swap its look without losing state in under half an hour. |
| D2 | A decal reload drops the decals on the ground. | Accept in debug; document. |
| D3 | The PR and HANDOVER wording about the "dead" shader poll. | Correct the HANDOVER row: "pins the shader poll with a test and stops it under `--shots` and `--bench`". |
| R1 | Rebuild order (final-review-A finding 8): `set_ao` takes `haze_bindings()` (`renderer.rs:1436`), so a haze reload may need an AO rebuild. | S6 is the test for this; S0 reads the code first. |
| R2 | `notify` on Windows may send several or odd events per save. | The debounce covers bursts; an editor that emits neither create nor modify is a documented gap. |
| R3 | `EngineConfig` literals in `crates/sf_cutscene/src/bin/play_scene.rs:447` and the tools. | Not verified that they use `..EngineConfig::default()`; clippy on the reverse deps shows it. |

---

# Build plan WP1.18 gizmos

Branch `wp/1.18-gizmos`, 7 h, Opus medium. Starts after 1.17 (and 11.11q0) are merged.

## Goal and scope

- **Goal:** world-space debug lines, depth tested, drawn in the scene pass; six F1 toggles, all off by default.
- **Out of scope:** thick lines, dashed lines, text labels, unit paths (the snapshot carries no routes), a frozen culling camera, minimum weapon range (it is not in `UnitStats`), `sf_sim` and the snapshot.

## What exists today

| Fact | Where |
|---|---|
| No line topology anywhere; screen-space lines only in `sf_ui` | `crates/sf_ui/src/draw.rs:368-374` |
| Scene pass has two colour targets (HDR and haze mask) and the depth buffer; effects are drawn last | `renderer.rs:2869-2921, 3178-3190` |
| A pipeline that leaves the mask alone uses `haze_mask::untouched_target()` | `renderer.rs:4472-4479` |
| Pipelines rebuilt on a sample-count change | `renderer.rs:1336-1415`; `resize` rebuilds targets only (`1233-1256`) |
| Every draw goes through `CountedPass::draw` with a `DrawGroup`; a source test pins the single `draw_indexed` site | `renderer.rs:3463-3530, 4542` |
| Per-frame instance lists use `DynamicInstances` and `fill_instances` | `renderer.rs:152, 2127-2140` |
| Weapon range and body size in cells; footprints | `sf_sim/src/units.rs:83, 95`; `sim_snapshot.rs:708-718, 1012-1030` |
| Haze islands are one quad per contact shadow | `renderer.rs:2967-2971`; `instancing.rs:869`; `shadow.rs:61-72` |
| Sun fit: `sun_shadow::footprint` and `fit` are public; `LightFrame.view_proj` | `sun_shadow.rs:85-92, 115, 139` |
| Terrain chunks: `LodPlanner::chunk_aabb`, `selection().level` with `NOT_DRAWN` | `lod.rs:295-301, 353, 368` |
| Ground height | `sf_data/src/map/mod.rs:522` (`height_at`) |
| F1 toggles are plain fields of the `Copy` struct `PanelState`; checkboxes in `view_toggles` | `debug_ui.rs:152-200, 568-573` |

## Design decisions

1. **One instance per segment, line-list topology, two vertices.** The vertex shader picks end `a` or `b` by vertex index. One-pixel lines, no viewport size needed. Thick quads can replace it later without changing callers.
2. **Drawn last in the scene pass**, after the effects (`renderer.rs:3189`). Targets: HDR with straight alpha blend, and `untouched_target()` for the mask. Depth compare `LessEqual`, no depth write.
3. **No pipeline depth bias.** WebGPU does not allow one on line topologies. Use a world lift plus a clip-space pull in the shader, both from RON.
4. **Drawn through `CountedPass::draw`** with a new `DrawGroup::Gizmos` and a two-index buffer, so the call-site test at 4542 holds. New counters `gizmo_draw_calls`, `gizmo_instances`.
5. **Empty buffer = no bind, no draw.** With all toggles off every picture is bit-identical.

## Data shapes

`crates/sf_render/src/gizmo.rs`:
- `#[repr(C)] struct GizmoLine { a: [f32; 4], b: [f32; 4], colour: [f32; 4] }` (48 bytes; `w` unused; linear RGB, straight alpha).
- `struct Gizmos { lines: Vec<GizmoLine>, cap: usize, dropped: u32 }` with `clear`, `line`, `cross`, `box_lines` (12 segments), `clip_box(inverse_view_proj)` (12 segments), `ground_rect`, `ground_circle(centre_xz, radius, segments, lift, height: impl Fn(f32, f32) -> f32, rgba)`.

`assets/config/debug_look.ron`, loader `sf_data::debug_look::DebugLook::{parse, embedded}`:

| Key (block `gizmos`) | Shipped | Range |
|---|---|---|
| `max_lines` | 16384 | 1024..=65536 |
| `circle_segments` | 32 | 8..=64 |
| `lift_m` | 0.10 | 0.0..=1.0 |
| `depth_pull` | 0.0005 | 0.0..=0.01 |
| `weapon_range`, `footprint`, `body`, `haze_island`, `sun_fit`, `tile_drawn`, `tile_culled` (RGBA each) | builder picks seven distinct colours | each channel 0.0..=1.0, alpha > 0 |

## Steps

| # | h | What | Files | Tests |
|---|---|---|---|---|
| S0 | 0.25 | Branch, fetch. Find where the renderer keeps the frame's `LightFrame`, and read the island quad's size in `haze_mask.rs` and its shader. | - | - |
| S1 | 0.75 | `debug_look.ron`, loader with range checks, licence line. Route `debug_look.ron` as Reload in `look_reload.rs`. | `assets/config/debug_look.ron`, `crates/sf_data/src/debug_look.rs`, `lib.rs`, `assets/LICENSES.md`, `look_reload.rs` | `the_shipped_debug_look_is_pinned` (literals); `a_value_out_of_range_is_refused` (one case per key); 1.17's literal list test updated |
| S2 | 1.0 | `Gizmos` buffer, CPU only. | `crates/sf_render/src/gizmo.rs`, `lib.rs` | `a_ground_circle_closes_and_follows_a_slope` (height `0.5 * x`: every end has `y == 0.5 * x + lift`, distance to centre in xz equals the radius, last `b` equals first `a`, count equals `segments`); `a_box_has_twelve_edges`; `a_full_buffer_drops_and_counts`; `the_instance_is_48_bytes` |
| S3 | 1.5 | `assets/shaders/gizmo.wgsl` (licence line), pipeline builder, field in `Renderer`, built in `build` and inside the `set_msaa` closure, `Renderer::set_gizmos(&[GizmoLine], depth_pull)`, the draw, `DrawGroup::Gizmos`, the two counters and their place in the `DrawStats` total (`renderer.rs:257`). Accessors `sun_light_frame() -> Option<LightFrame>` and `terrain_chunk_boxes()` (box and level or culled, from the planner). | `renderer.rs`, `gizmo.rs`, shader | S4 |
| S4 | 1.0 | New module `crates/sf_render/tests/gpu/gizmo_gpu.rs`. | as named, `tests/gpu/main.rs`, tsv | `a_line_lands_on_its_pixels_at_1x_and_4x` (64 x 64, a horizontal segment through the projected screen centre; at least 90 % of the columns of its span differ from the base picture in the line's row ±1; rows four away are equal to the base; then `set_msaa(4)` on the same renderer and again, then back to 1); `a_line_under_the_ground_is_hidden` (picture equal to the base bit for bit); `an_empty_buffer_draws_nothing` (after a frame with lines: picture equal to the base, `gizmo_draw_calls == 0`); `a_line_leaves_the_haze_mask_alone` (haze on: pixels four or more away from the line equal the base) |
| S5 | 1.5 | New `crates/sf_game/src/debug_gizmos.rs`: `#[derive(Clone, Copy, Default)] struct GizmoToggles { weapon_range, footprints, body_radius, haze_islands, sun_fit, terrain_tiles: bool }`; `fn active(&GizmoToggles, shots: bool, bench: bool) -> bool`; `fn fill(out, toggles, look, snap, alpha, map, shadows, sun, tiles)`. Cells to metres with the existing cell-size constant; positions interpolated with the helper the selection rings use. | `debug_gizmos.rs`, `lib.rs` | `all_toggles_off_fill_nothing`; `a_weapon_range_circle_has_the_radius_of_the_stats` (a shipped armed unit; radius equals a literal in metres; a unit with range 0 gets none); `a_body_circle_has_half_the_size`; `a_footprint_outline_covers_the_cells_of_the_structure`; `one_island_outline_per_contact_shadow`; `the_sun_box_has_twelve_edges_and_the_footprint_four`; `culled_and_drawn_tiles_get_their_own_colour`; `nothing_is_filled_under_shots_or_bench` |
| S6 | 0.5 | `PanelState.gizmos: GizmoToggles`; a "Debug lines" group of six checkboxes with hover texts in `view_toggles`; the runner clears, fills and hands over before `hud.draw` (`runner.rs:4194`), and sends an empty list once when the last toggle goes off. | `debug_ui.rs`, `runner.rs` | `the_gizmo_toggles_start_off`; `the_six_gizmo_checkboxes_are_in_the_view_section` (with the `texts` helper at `debug_ui.rs:821`); extend `builds_every_panel_with_the_expected_widgets` (852) |
| S7 | 0.5 | Pictures, docs, mutations, PR. | docs | - |

## Mutations

| Mutation | Test that must fail |
|---|---|
| Leave the gizmo pipeline out of the `set_msaa` closure | `a_line_lands_on_its_pixels_at_1x_and_4x` (validation error at 4 samples) |
| Depth compare `Always` | `a_line_under_the_ground_is_hidden` |
| Mask target written instead of untouched | `a_line_leaves_the_haze_mask_alone` |
| Draw even when the count is 0 | `an_empty_buffer_draws_nothing` |
| Circle height from the centre only | `a_ground_circle_closes_and_follows_a_slope` |
| Radius without the cell size | `a_weapon_range_circle_has_the_radius_of_the_stats` |
| `active` ignores `shots` | `nothing_is_filled_under_shots_or_bench` |
| A toggle defaults to true | `the_gizmo_toggles_start_off` |

## Goldens and pins

None may move: every GPU golden under `crates/sf_render/tests/golden/`, every draw-call pin, every `.expected`. The proof that "off = unchanged" is the existing golden tests passing untouched plus `an_empty_buffer_draws_nothing`.

## Docs and table rows

- New `docs/rules/debug_gizmos.md`: the six categories, where each number comes from, colours and keys, the one-frame lag of sun fit and tiles, gaps.
- `docs/architecture.md` §12, `docs/rules/README.md`, `docs/rules/hot_reload.md` (new route), `docs/progress.md`, `PLAN.md` row.
- tsv: `sf_render	gpu::gizmo_gpu	gpu	-	-` and `sf_game	gpu::gizmo_pictures	gpu	-	-`.

## Commands

```
scripts/cargo-slot.sh a fmt -p sf_data -p sf_render -p sf_game -- --check
scripts/cargo-slot.sh a clippy -j 2 -p sf_data -p sf_render -p sf_game -p sf_demo -p sf_editor -p sf_headless --all-targets -- -D warnings
python -I scripts/pick_tests.py --base origin/main --run --slot a --also sf_render/gpu::gizmo_gpu --also sf_game/gpu::gizmo_pictures --also sf_render/gpu::screenshot --also sf_render/gpu::msaa_gpu --also sf_render/gpu::haze_gpu --also sf_render/gpu::terrain_screenshot --also sf_render/gpu::instancing_screenshot
python -I scripts/pick_tests.py --check
```

## Pictures (`docs/screenshots/wp1.18/`, JPG, software adapter, no `SF_TEST_GPU`)

`--shots` cannot make them, because gizmos are off there. An ignored picture-writer test `gpu::gizmo_pictures` in `crates/sf_game/tests/gpu/` calls `debug_gizmos::fill` and writes with `SF_SAVE_SHOTS`.

| Picture | Shows |
|---|---|
| `ranges_footprints.jpg` | weapon range and body circles on units, footprint outlines on structures |
| `haze_islands.jpg` | island outlines with the haze on |
| `sun_fit.jpg` | the light box and the camera footprint at a far zoom |
| `line_1x_4x.jpg` | the same crop at 1x and 4x |

## Risks and decisions

| # | Question | Recommendation |
|---|---|---|
| D1 | Scene pass (lines are graded, hazed and get AO) or an own pass after the grade (exact colours, but needs the multisampled depth as a texture)? | Scene pass. Saturated colours stay readable; state it as a gap. |
| D2 | Culled tiles lie outside the view, so their boxes are not visible without a frozen culling camera. | Ship drawn tiles by level plus culled boxes in their own colour (visible at the screen edge and with MSAA off/on alike), write the gap down, and leave "freeze culling" for a later package. |
| D3 | Gizmos under `--bench`? | Off, as under `--shots`. |
| D4 | File name `debug_look.ron` shared with 1.19's `timing` block. | Yes; one debug file. |
| R1 | Software rasterisers place one-pixel lines slightly differently. | The pixel test allows the row ±1; if WARP and lavapipe still differ, report it as a gap, do not loosen further. |
| R2 | The island outline repeats the island quad's size on the CPU. | Not verified where the quad's extent is set; if it is in the shader, name the outline "approximate" in the doc. |
| R3 | The "no depth bias on lines" rule was not checked against the wgpu version in the lockfile. | The shader pull works either way. |

---

# Build plan WP1.19 gpu-spans

Branch `wp/1.19-gpu-spans`, 6 h, Opus medium. Starts after 1.18 is merged.

## Goal and scope

- **Goal:** named GPU spans replace the ten fixed stamps; smoke, icons, UI and the egui overlay get their own span; a 120-frame store gives average and p99; the F1 panel shows one table of GPU spans and CPU laps.
- **Out of scope:** pipeline statistics, timestamps inside passes, the bench file format, the hitch log file, a VRAM list (that is X2).

## What exists today

| Fact | Where |
|---|---|
| `STAMPS = 10`, one query set, 4 read-back slots, non-blocking | `crates/sf_render/src/gpu_timer.rs:28-42, 79-216` |
| `PassTimes` computed from fixed words; scene = stamp 1→2 minus AO minus bloom, so it includes the smoke | `gpu_timer.rs:44-65, 177-195` |
| No test in `gpu_timer.rs` | whole file |
| Marks in `draw`, which takes `&self` | `renderer.rs:2861-2868, 3196-3273` |
| Frame begin and end, the UI hook and the egui paint | `renderer.rs:1768-1801` |
| `take_gpu_frame_times`, `take_gpu_pass_times` | `renderer.rs:1074-1093` |
| Users: bench (`runner.rs:3416-3432`), F1 (`runner.rs:4187-4191`), cost tests (`tests/gpu/dust_cost.rs:165`, `foliage_cost.rs:188`, `tests/skinning.rs:503`) | as named |
| F1 GPU line and its test | `debug_ui.rs:264-286, 717-731` |
| CPU laps: `FrameParts` (10 fields) is a private field of `HitchLog`, no getter | `hitch.rs:50-73, 215-220, 347-382` |
| Nearest-rank percentile | `bench.rs:220`, test at 715 |
| The frame graph label uses 10 px text | `debug_ui.rs:307` |

## Design decisions

1. **Sequential queries.** Query 0 is the frame start. Each `span_begin` and `span_end` takes the next index; the frame end takes the last. Only `0..used` is resolved and copied, so no unwritten query is ever resolved. Capacity `2 + 2 * 16 = 34` queries.
2. **A pure `SpanBook`** does the bookkeeping (no device): names, begin and end index, depth, overflow count. `GpuTimer` holds it in a `RefCell`, because `draw` is `&self`.
3. **Names are constants** in `gpu_timer.rs`: `sun_shadow`, `scene`, `ao`, `composite` (inside `ao`, or alone when only the haze runs), `smoke`, `bloom`, `grade`, `icons`, `ui`, `overlay`. `SPAN_ORDER` gives the table order.
4. **`PassTimes` is a view:** `FrameSpans::pass_times()`. `frame_ms` = frame; `shadow_ms` = frame start to the end of `sun_shadow` (as today, uploads included); `scene_ms` = `scene` + `smoke`; `post_ms` = `grade`; `ao_ms` = `ao`, or `composite` when it stands alone; `composite_ms` = `composite`; `bloom_ms` = `bloom`.
5. **The store lives in `sf_game`** and is fed only while F1 is open and no bench runs, as today.

## Data shapes

- `sf_render`: `struct Span { name: &'static str, start_ms: f64, ms: f64, depth: u8 }`; `struct FrameSpans { frame_ms: f64, spans: Vec<Span>, dropped: u32 }`; `Renderer::take_gpu_spans() -> Vec<(u64, FrameSpans)>`. `take_gpu_pass_times` and `take_gpu_frame_times` map over the same list.
- `sf_game/src/span_store.rs`: `struct SpanStore { window: usize, rows: Vec<(&'static str, VecDeque<f32>)> }` with `push(name, ms)`, `last`, `avg`, `p99` (nearest rank, the function at `bench.rs:220`), `clear`.
- `HitchLog::last_parts() -> FrameParts`: the laps of the last finished frame.
- `PanelData.timing: Option<TimingTable>` with rows `(name, last, avg, p99)` for GPU and for CPU; GPU rows `None` without timestamps.
- `debug_look.ron`, block `timing`: `window_frames: 120` (30..=600), `text_px: 12.0` (12.0..=24.0).

## Steps

| # | h | What | Files | Tests |
|---|---|---|---|---|
| S0 | 0.25 | Branch, fetch. Save one `--bench` JSON of `origin/main` to a scratch folder (keys only are compared). | - | - |
| S1 | 1.0 | `SpanBook`, pure, and `pass_times` as a pure function of spans. | `gpu_timer.rs` | `spans_take_queries_in_order_and_close`; `a_span_inside_another_has_depth_one`; `an_unclosed_span_is_dropped_and_counted`; `the_seventeenth_span_is_dropped_and_counted`; `the_span_names_are_pinned` (literals); `pass_times_from_spans_match_the_old_stamp_formula` (literal ticks for ten stamps; the old formula written out in the test as literals of the expected milliseconds) |
| S2 | 1.0 | `GpuTimer` on the book: `span_begin`, `span_end`, resolve `0..used`, the slot keeps the frame's book, `collect` builds `FrameSpans`. Remove `mark` and `STAMPS`. | `gpu_timer.rs` | S6 |
| S3 | 1.0 | Renderer: spans round the sun shadow, the scene pass, AO, composite, smoke, bloom, grade, icons in `draw`; round the UI hook and `paint_overlay` in `render_with`. `take_gpu_spans`. The gizmo draw of 1.18 stays inside `scene`. | `renderer.rs`, `lib.rs` | S6 |
| S4 | 0.75 | `SpanStore`; the `timing` block and its loader checks. | `span_store.rs`, `lib.rs`, `sf_data/src/debug_look.rs`, `debug_look.ron` | `the_store_keeps_the_last_window_frames`; `p99_is_nearest_rank` (100 values 1..=100 → 99); `a_name_never_pushed_has_no_row`; `the_shipped_timing_block_is_pinned`; `a_text_size_under_12_is_refused` |
| S5 | 1.0 | `HitchLog::last_parts`. Runner: at `4187-4191` take spans, feed the store, keep `gpu_passes` from `pass_times()`; push the ten laps of the last frame. F1: a "Timings" header under the frame graph with a grid `name / last / avg / p99`, GPU rows then CPU rows, text at `text_px`. `gpu_line` and its test stay untouched. | `hitch.rs`, `runner.rs`, `debug_ui.rs` | `last_parts_are_those_of_the_finished_frame`; `the_timing_table_lists_gpu_spans_then_cpu_laps`; `the_timing_table_says_n_a_without_gpu_times` (CPU rows still there); `the_timing_text_is_at_least_12_px` (walk the shapes, as `texts` does) |
| S6 | 0.5 | New module `crates/sf_render/tests/gpu/gpu_spans.rs`. Run the bench key comparison against S0. | as named, `main.rs`, tsv | `a_frame_reports_its_spans_or_nothing`: with timing on, 8 frames with smoke, bloom, AO and haze on: every name of `SPAN_ORDER` that was recorded appears once, in order, each `ms >= 0`, `composite` has depth 1 inside `ao`, the sum of depth-0 spans is at most `frame_ms`; when `enable_gpu_timing()` is false the list is empty (the pattern of `dust_cost.rs:165`). `the_old_views_still_answer`: `take_gpu_pass_times` gives one entry per measured frame |
| S7 | 0.5 | Docs, mutations, PR. | docs | - |

## Mutations

| Mutation | Test that must fail |
|---|---|
| `scene_ms` without the smoke span | `pass_times_from_spans_match_the_old_stamp_formula` |
| Resolve the full query range instead of `0..used` | `a_frame_reports_its_spans_or_nothing` (validation error or zero spans); if it passes on the software adapter, say so and keep the rule in a comment |
| Swap `span_end` of `ao` and `composite` | `a_span_inside_another_has_depth_one` |
| No capacity check | `the_seventeenth_span_is_dropped_and_counted` |
| p99 by interpolation | `p99_is_nearest_rank` |
| Table text at 10 px | `the_timing_text_is_at_least_12_px` |
| `last_parts` returns the running frame's laps | `last_parts_are_those_of_the_finished_frame` |

## Goldens and pins

None may move. GPU goldens are untouched (timestamps do not draw). `bench.rs` tests, above all `the_report_is_valid_json_with_the_documented_keys` (801), pass unmodified. `the_gpu_line_names_the_passes_or_says_n_a` passes unmodified. `dust_cost`, `foliage_cost` and `skinning` compile against the kept `take_gpu_frame_times`.

## Docs and table rows

- New `docs/rules/frame_timing.md`: span names, what each covers, the `PassTimes` mapping, the store, the one-frame lag of the laps, "n/a".
- `docs/rules/hitch_log.md` (`last_parts`), `docs/architecture.md` §12 and §17, `docs/rules/README.md`, `docs/progress.md`, `PLAN.md` row.
- tsv: `sf_render	gpu::gpu_spans	gpu	-	-`.

## Commands

```
scripts/cargo-slot.sh a fmt -p sf_data -p sf_render -p sf_game -- --check
scripts/cargo-slot.sh a clippy -j 2 -p sf_data -p sf_render -p sf_game -p sf_demo -p sf_editor -p sf_headless --all-targets -- -D warnings
python -I scripts/pick_tests.py --base origin/main --run --slot a --also sf_render/gpu::gpu_spans --also sf_render/gpu::dust_cost --also sf_render/gpu::foliage_cost --also sf_render/skinning --also sf_game/logic::bench_scene
python -I scripts/pick_tests.py --check
```

## Pictures

One: `docs/screenshots/wp1.19/timing_table.jpg`, the F1 panel with the table in a real match on the laptop GPU (the software adapter may show "n/a"). This one picture is made on hardware; say so in the README.

## Risks and decisions

| # | Question | Recommendation |
|---|---|---|
| D1 | Keep the one-line GPU summary beside the new table? | Keep; it and its test stay as they are. |
| D2 | `window_frames` and `text_px` in RON or as constants like `GRAPH_SIZE` (`debug_ui.rs:203`)? | RON, in `debug_look.ron`, so the rule has no exception. |
| D3 | The existing 10 px label of the frame graph (`debug_ui.rs:307`). | Raise it to 12 in this PR (one line); it is a debug panel, but the floor then has no exception. |
| R1 | `scene_ms` becomes a sum of two spans instead of a difference of stamps. | The meaning is the same; numbers differ by noise only. State it in the PR. |
| R2 | Twenty more timestamp writes per frame while F1 is open. | Expected to be negligible; give the before/after GPU frame time from the laptop (checklist line 5). |
| R3 | The software adapters may lack timestamp queries, so CI may only run the "nothing" branch of the GPU test. | The pure `SpanBook` tests carry the logic; say which branch CI ran. |

## Not verified (all three plans)

- I ran nothing; every statement comes from reading source at 90667d14.
- The package names of the tools for clippy (`sf_demo`, `sf_editor`, `sf_headless`) are taken from the tree in `PLAN.md` §1.1, not from their manifests.
- Whether `set_haze` already rebuilds AO, and how `set_terrain` orders its rebuilds.
- How each of the 12 "restart needed" look files is held at run time; I checked `fog_look` (a `OnceLock`, `fog_view.rs:39`), `anim_look`, `vehicle_look` and `terrain_look` only.
- Where the renderer stores the frame's `LightFrame`, and where the haze island quad gets its size.
- The first two entries of the shared quad index buffer; the plan uses an own two-index buffer for that reason.
- When `HitchLog` resets `parts` between frames.
- The wgpu behaviour for depth bias on lines and for resolving unwritten timestamp queries.
