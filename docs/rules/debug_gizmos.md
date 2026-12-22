# Debug gizmo lines (WP1.18, presentation only)

World-space debug lines drawn in the scene pass, behind six F1 panel toggles ("Debug lines"), all off
by default. Nothing here reads or writes `sf_sim`; no checksum depends on it. With every toggle off
the picture is the one from before this package, bit for bit (`an_empty_buffer_draws_nothing`, and
every existing GPU golden stays untouched).

## The six categories

| Toggle | Colour (`debug_look.ron`) | What it shows | Source |
|---|---|---|---|
| Weapon range | `weapon_range` | A ground circle at each armed unit's weapon range | `UnitStats::weapon_range` (cells, `sf_math::render_bridge::cells_to_metres`) |
| Body radius | `body` | A ground circle at half each unit's body size | `UnitStats::size` (cells), halved |
| Footprints | `footprint` | A ground rectangle over the cells each structure covers | `SimSnapshot::plinths` |
| Haze islands | `haze_island` | An outline near each unit's haze clear island | `Instancer::shadow_instances` (the contact shadow's own rotated rectangle; approximate, see below) |
| Sun fit | `sun_fit` | The sun shadow map's fitted box (12 edges) and the camera footprint it was fitted to (4 edges) | `Renderer::sun_light_frame`, `sun_shadow::footprint` (the footprint edges use the ground range's high point, `ground.1`, so they can float a little above hilly terrain) |
| Terrain tiles | `tile_drawn` / `tile_culled` | A box per terrain chunk: drawn chunks in `tile_drawn`, culled ones in `tile_culled` | `Renderer::terrain_chunk_boxes` |

`crates/sf_game/src/debug_gizmos.rs`: `GizmoToggles` (the six booleans, `Default` is all off),
`active(toggles, shots, bench)` (gizmos never fill under `--shots` or `--bench`, like every other
debug overlay), and `fill(...)` which appends this frame's lines into the CPU buffer. The runner
(`runner.rs`) clears the buffer, calls `fill` when `active` says so, and hands it to
[`Renderer::set_gizmos`]; when the last toggle turns off it sends one empty list so the picture goes
back to bit-identical rather than keeping the last frame's lines forever.

## One frame behind

The sun fit box and the terrain tile boxes are read from the *previous* frame's renderer state
(`Renderer::sun_light_frame`, `Renderer::terrain_chunk_boxes`): both are filled during `render`, so
the gizmos for frame *n* show the sun fit and the tile selection of frame *n - 1*. One frame of lag,
not visible at the game's frame rate.

## Gaps

- **The haze island outline is approximate.** It draws the contact shadow's own rotated rectangle
  (`ShadowInstance::shape` at `ShadowInstance::centre`), not the softened superellipse the GPU shader
  (`haze_island.wgsl`, `haze_mask::island_value`) actually draws a little outside it. Good enough to
  see which unit an island belongs to; not a pixel-exact outline.
- **Culled terrain tiles are drawn in their own colour, not hidden.** `LodPlanner::selection` only
  knows level *or* culled for a chunk that was *tested* last frame, not a frozen culling camera: a
  tile outside every frustum this session has tested is simply absent from
  `Renderer::terrain_chunk_boxes` until the camera turns toward it. There is no "freeze the culling
  camera" debug mode yet (future package).
- Thick lines, dashed lines, text labels, unit paths and a minimum weapon range are out of scope (the
  snapshot carries no routes; `UnitStats` has no minimum range field).

## Drawing, depth and the haze mask

One instance per line segment (two vertices picked by `vertex_index` in `gizmo.wgsl`), line-list
topology, drawn last in the scene pass through `CountedPass::draw` with `DrawGroup::Gizmos` (a 2-index
buffer, so the renderer's single `draw_indexed` call-site stays singular). Straight alpha into the HDR
target; the haze mask (target 1) is left untouched (`haze_mask::untouched_target()`), so a gizmo never
marks or clears a haze island. Depth tested (`LessEqual`) against the scene's depth, never written: a
line under the ground is hidden, one on top draws over whatever is there. WebGPU allows no pipeline
depth bias on line topologies, so instead the shader pulls the clip depth toward the camera by
`depth_pull` (a fraction of `clip.w`, an override constant so a changed `debug_look.ron` value need
not rebuild the pipeline unless it actually changed) and every line is lifted `lift_m` world metres
above the ground. An empty buffer binds nothing and draws nothing (`gizmo_draw_calls` stays 0).

## `debug_look.ron`

Hot-reloaded in debug builds (`crates/sf_game/src/look_reload.rs`, `Target::Gizmos`); shared with
1.19's `timing` block (one debug file). `gizmos` block: `max_lines` (the CPU buffer's capacity; past
it a frame drops the rest and counts them, `Gizmos::dropped`), `circle_segments` (a weapon range or
body radius circle), `lift_m`, `depth_pull`, and the seven colours of the table above (linear RGB,
straight alpha, each channel `0.0..=1.0`, alpha above 0).
