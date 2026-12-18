# Vehicle pipeline: findings of the WP11.8-0 spike (01-12-2026)

Question: can one Blender-hosted script build a textured, game-ready tank from an own design
sheet and CC0 photographs, reproducibly, inside the budgets and the conventions, and does it
look right in the game? Answer for this spike: **yes for the pipeline** (the numbers below), and
**the in-game picture is promising** (screenshots in `docs/screenshots/wp11.8-0/`); whether the
shapes are good enough is Tijmen's look check. Nothing in `sf_sim`, `sf_ai` or any checksum
changed, and no role of `unit_defs.ron` uses the file.

Scripts and install notes: `tools/vehicles/` (`README.md`). Since WP11.8a the shared modules named below live in `tools/blender_kit/` (`docs/pipeline/blender_kit.md`); the model and its hash did not change. Design sheet:
`tools/vehicles/sheets/meridian_heavy_tank.json`. Result:
`assets/source/vehicles/meridian_heavy_tank.glb`.

## What was built

`meridian_heavy_tank`, from function: `unit_defs.ron` kind 20 (tracked, size 1.5 cells = 6 m,
`twin_cannon`, a turret) and the Meridian shape language (rounded: lofted rounded sections,
chamfered fenders, a domed-wedge turret; turret and barrel oversized). Twin barrels with muzzle
brakes, side skirts, road wheels, hatches, smoke launchers. Not copied from any other game.

| Thing | Value (measured: `sf_asset_check`, `build_vehicle.py --info-out`) |
|---|---|
| Triangles LOD0 / LOD1 / LOD2 | **3,080 / 880 / 240** (budget 4,000 / 1,200 / 300) |
| Nodes | `hull` -> `turret` -> `barrel` -> `muzzle_l`, `muzzle_r`; `fx_smoke_1/2`, `fx_fire_1/2` under the hull; translations only |
| Material, texture | 1 material (OPAQUE), 1 base-colour PNG 512x512 RGBA shared by the 3 levels, 338,800 bytes |
| Size | 5.93 x 2.85 x 3.80 m (X length, Y height, Z width incl. the skirts); ground at Y = 0; front +X |
| Team mask | alpha 0 over grey in 5 bands facing up (turret roof ring, a bar on the turret front, rear deck bar, two fender bars); the checker's measure is inside 3-25 % (4.4 % of the covered texels by the script's own count) |
| Checker | `PASS`, **no finding at all** (no `team-mask` warning). Pinned by `tools/sf_asset_check/tests/vehicle_spike.rs` |
| File | 573,696 bytes |

## Steps

1. **Geometry** (`bk_mesh.py` in the kit, `vk_design.py`): numpy lofts of rounded rectangles, rounded
   boxes, prisms and cylinders; every primitive is a *named piece*; the three levels use the same
   numbers with fewer segments and details (LOD2 drops wheels, skirts and fenders).
2. **Atlas** (`bk_paint.py` in the kit): each piece is projected on its dominant axes; pieces of one part
   that face the same way and do not overlap share a chart; charts are shelf-packed with a
   bisection on the texel density (36.1 texels/m at 512). Undersides and inward-facing side faces
   (hidden from the game camera) are mapped to one 6x6 px dark patch. The same piece name in
   every level gives the same chart, so one image serves all three levels.
3. **Paint**: every texel's colour is a *function of its place on the model*, so seams between
   charts and levels agree: camouflage (3 tones by quantile of seeded 3D noise, domain-warped),
   tone drift and rain streaks, panel seams, track-link lines, rust (the orange of the CC0
   photograph, as a mask and colour), chipped paint on convex hard edges (dark rust, bare steel),
   dust and mud from the ground up from a CC0 photograph, ambient occlusion by 24 BVH rays per
   texel, the team bands. No renderer is involved.
4. **Export** (`bk_glb.py` and `vk_glb.py`): own GLB writer, fixed key order, no timestamps, own PNG writer
   (zlib level 9, colour kept under alpha 0).

## Reproducibility

Two runs of the final script on 01-12-2026 (after the fix round) gave the same bytes; five runs of the script before it did too. The committed file:

`SHA-256 d26f21337655bba294713026236a1c05077eb82444ffe397af7c784cd389e516`, 573,696 bytes (pinned by `vehicle_spike.rs`, so the file and this page cannot drift)

No Cycles bake is used, so the open question of the spike (is a Cycles texture bake byte-identical from run to run?) does not arise: the image is composed in
numpy and every input is pinned (Blender 4.2.23, numpy 1.24.3, the three photographs by
SHA-256, the camouflage seed in the sheet). Not measured: another PC, Linux, another Blender or
numpy build (float noise could differ there; the pin is these versions).

## Time and memory

Measured on the spike PC (Windows 11, 12 logical cores), nothing else running, alternating runs,
seconds inside the script (Blender start adds about 2 s):

| | 512 px | 1024 px |
|---|---|---|
| Run 1 / run 2 | 12.9 s / 11.9 s | 52.6 s / 53.0 s |
| Timing note | quiet machine, before the review-round fix | quiet machine, before the fix; after it one 1024 run took 85.7 s while Cycles renders ran in parallel (busy machine, not comparable), 512 after the fix 13.1 s |
| Of which occlusion rays | 8.6 s | 41.6 s (paint 1.4 s vs 8.7 s) |
| Texels/m | 36.1 | 77.5 |
| PNG in the GLB | 338,800 B | 1,005,952 B |
| GLB | 573,696 B | 1,240,852 B |
| **GPU memory** (RGBA8 sRGB, full mip chain, one upload for the 3 levels) | **1,398,100 B (1.33 MiB)** | **5,592,404 B (5.33 MiB)** |

The 512 figure is pinned by `vehicle_spike_load.rs` (`texture_bytes`, the engine's own counter);
the 1024 figure is the same formula, the 1024 file passes the checker too, but it was not
loaded in a renderer. A GPU-side upload test (`Renderer::headless` on the software adapter) hung
on this PC and was left out; the game itself drew the 512 texture on a GTX 1650 (below). At 30
px long the texture is far finer than the screen shows, so 512 is the proposed default (16
vehicles: about 22 MB; at 1024 about 90 MB).

## In the game

`sf_game --crowd --fight --vehicle-trial --focus 512,512 --shots <dir> --shots-tick 150
--shots-zooms 0.15,0.3` (dev look entry: `assets/config/vehicle_trial.ron`, flag
`--vehicle-trial`, `sf_game::vehicle_trial`, a pack `vehicle_trial` in `models.ron`; presentation
only, the world is built from the unchanged definitions). The heavy tanks of both sides are
drawn with the model; the light tanks beside them are set v5.

* `docs/screenshots/wp11.8-0/game_default_zoom0.30_tick358.png`: default zoom (0.30), tick 358.
* `docs/screenshots/wp11.8-0/game_zoom0.15_tick222.png`: closer, tick 222. The turrets point in
  different directions in both shots (the sim turns them at their targets); the loader reads
  `turret` as a yaw joint and `barrel` as a pitch joint (`vehicle_spike_load.rs`). No frame
  sequence of one turret turning was recorded: that is shown by the different headings, not by a
  timeline.
* Stripes in the player colours (red, blue) are visible in the screenshots from the game camera.

## Renders (`docs/screenshots/wp11.8-0/renders/`, Cycles CPU, own light, so not the game's look)

* `new_three_quarter.png`, `new_top_colours.png` (the four player colours from above: red, blue,
  yellow, magenta; stripes visible in all four), `new_game_zoom.png` (about 30 px long, box
  filter then nearest upscale x8).
* `compare_three_quarter.png`, `compare_game_zoom.png`: left to right **set v5**, **a2** (set v5
  geometry with the same texture step), **new** shapes.
* `v5_*`, `a2_*`, `new_*` per model. `*_silhouette.png`: top and side silhouettes with a 1 m grid
  (red line every 4 m = one cell), the ground line in green, for the B5/B11 look check (`v5_silhouette.png` and
  `a2_silhouette.png` are byte-identical: a2 is the set v5 geometry with only a new texture); **only
  `onderzoeker` or `reviewer` compare it with other games**, the builder looked at nothing of
  them.

## Option a2 (set v5 geometry with the texture step)

`build_vehicle.py --from-glb assets/set_v5/meridian_heavy_tank.glb`: the file is read as it is
(1,936 / 476 / 132 triangles, 6 materials, vertex colours). It has no UVs and its triangles share
no vertices, so every visible triangle gets its own isometric island (density 18.7 texels/m,
lower than the new tank's), the colour is the vertex colour (material x `COLOR_0`), and the
`team` triangles become the mask (8.7 %). The same wear, rust and dirt layers go on top. Checker:
`PASS`. Verdict for Tijmen's look check: a2 keeps the blocky shapes and gains grime; the new
shapes read as a different tank.

## What did not work or is open

* **Silhouette from above is boxy**: the track runs, skirts and fenders make a near-rectangle
  (only the fender corners are cut). A look-check point; the sheet can taper it.
* **Fixed in the review round:** (1) the fender polygon crossed itself (`front_cut` 0.55 on a 0.72 m
  wide fender), which made a black wedge on both fenders in the top view; `front_cut` is 0.35 now and
  `slab_xz` asserts convexity (a rebuild with 0.55 stops with that assertion). (2) Unused atlas texels were
  RGBA (0,0,0,0), which the engine reads as full team mask over black and the mips averaged in (mean leak
  0.7 / 3.8 / 8.3 % at mips 3 / 4 / 5, worst block 53-86 %, found by the sweep, invisible to the checker).
  Now every texel outside the charts is alpha 255 and the colour is dilated, the rest the mean paint colour;
  `no_texel_outside_the_charts_is_team_mask_so_the_mips_do_not_leak_it` fails on the old file (61,205 texels
  with alpha < 255 outside the charts).
* **Packaging:** `assets/source/` is inside `assets/`, so it would ship with the game unless packaging
  excludes it (PR #176 raises the same question for `assets/source/makehuman/`). Not changed here.
* **The "1 fps" in the default-zoom screenshot** is a `--shots` start-up artefact, not a cost of the model:
  a `--shots` run is about 70 frames, all inside the start-up hitch window (the checker prints 0 frames after
  the first 90). Four runs on this PC (debug build, alternating without and with `--vehicle-trial`, same
  scene): frame ms avg 150.2 / 154.8 / 158.3 / 160.0 and build+cull+LOD 0.71 / 0.70 / 0.69 / 0.74 ms, so no
  difference beyond noise; but these are start-up frames, not a steady-state benchmark. The longer 480-frame
  run with the flag showed 60 fps in its first screenshot and frame ms avg 31 (p99 24) over 450 samples.
* Texture density is 36 texels/m at 512 and only 45 % of the image is used (the shelf packer
  and charts leave gaps); a tighter packer would raise it.
* Hull sides above the tracks are hidden by skirts; wheels and tracks are small at game zoom
  (the spike's open question whether tracks should visibly move stays open: no moving tracks were tried).
* The dev look entry needs a pack entry for the file in `models.ron`, a config file; `unit_defs.ron`
  does not name it.
* Not measured: the renderer-side GPU memory (see above), Linux/second PC, the `sf_game` frame
  cost of the textured model.
* Colour: the in-game light differs from the Cycles renders; judge the look from the screenshots.
* Rust tests run here: `sf_data`, `sf_render --test cpu -- vehicle_spike_load::`, `sf_asset_check --test
  vehicle_spike`, `sf_game --test logic -- vehicle_trial_look::`; the full workspace run is CI's.

## Mutations tried (and which test caught them)

* `with_trial` never calling `replace_model`: `with_the_flag_the_heavy_tank_...` and
  `the_flag_names_the_role_and_file_of_the_shipped_entry` failed.
* A GLB built with no team bands: `the_spike_tank_passes_the_checker_with_no_finding` and
  `the_spike_tank_has_the_measured_counts` failed (no mask).
* A GLB with one huge team band (hull top and sides): the same two tests failed (share above 25 %).
