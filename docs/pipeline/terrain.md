# Photo terrain spike (WP11.10-0): findings

Date 01-12-2026. Grass and road tiles from CC0 sources, made with Blender (headless), drawn on the
terrain behind the dev switch `sf_game --terrain-photo`. The other four types (water, rock, ore,
bridge) keep their generated look. Plan: section 6b of the vehicles/buildings/terrain plan,
"Spike 11.10-0". Pipeline and pins: `tools/terrain/README.md`. Everything below was measured on the
reference laptop (GTX 1650, Windows, DX12) unless it says otherwise.

## What was built

| Part | Where |
|---|---|
| Tile script (Blender 4.2.23 headless + numpy, own PNG writer) | `tools/terrain/build_tiles.py` |
| Two tiles, 1024 x 1024 px, 8-bit RGB | `assets/terrain/grass.png`, `assets/terrain/road.png` |
| Which types, tile size in metres, repeat fix numbers | `assets/config/terrain_photo.ron` |
| Loader and checks | `crates/sf_render/src/terrain_photo.rs` |
| A second texture array (binding 6 of the terrain bind group; a 1 x 1 dummy when off), the per-layer mapping and the repeat fix | `terrain_gpu.rs`, `assets/shaders/terrain.wgsl` |
| Dev switch | `sf_game --terrain-photo` (`Renderer::set_terrain_photo` before `set_terrain`) |
| Tests | `crates/sf_render/tests/terrain_photo.rs`, and the photo tiles added to `terrain_readability.rs` |

The photo tiles sit **beside** the generated 128 x 128 array, not in it: that array has one size for
all layers, and the generated look must stay as it is. Blending between types is unchanged (the cell
index and the four-cell ramp pick a layer per cell; a photo layer is sampled instead of the generated
one). Mips: `BaseTexture::mip_chain` (linear light), so the far zoom falls to each tile's mean.

## Sources (licences checked on the asset pages and https://polyhaven.com/license, 01-12-2026: CC0)

| Tile | Source | Author | Input SHA-256 (2k diffuse) |
|---|---|---|---|
| grass | Poly Haven "Grass Ground", https://polyhaven.com/a/grass_ground | Charlotte Baglioni | `711341bc...6620` |
| road | Poly Haven "Gravel Road", https://polyhaven.com/a/gravel_road | Amal Kumar | `a726578e...7471` |

Full hashes (also of the height maps), URLs and the changes are in `tools/terrain/README.md` and
`assets/LICENSES.md`. The asset pages do not say "tileable"; the script checks it (below).

## Acceptance

1. **Two runs, byte-identical: yes.** Two headless Blender runs gave the same bytes (this PC, Windows,
   Blender's Python and numpy; a different zlib may write other bytes for the same pixels, and the hash
   test then says so).
   * `grass.png` `6b58c9a90326894f2108b337692fab91134b6c0ee76c9d86b995fd0a2a0172f1`
   * `road.png` `3d245e8021a5a33739c0ab22f0e95ed2e4a49447dfd39c27f9b11f43c3067b87`
   * The 512 px versions of the comparison (not committed): grass
     `b1c1bf46632d48a52bea025e2d00a1e7ad5f64b5eba1167cad2ff5ec0cb1e82e`, road
     `a69c2b6cbb889257fdac2f948dc14539bdacc0113d9293a06c2488efe40071f5`.
   Pinned by `the_shipped_tiles_are_the_ones_the_script_makes` (a flipped bit in `grass.png` fails it;
   tried).
2. **Mean within 40 of the minimap colour: yes, the distance is 0.00.** The script grades each channel
   until the tile's mean (sRGB bytes, the way `terrain_look` tests measure) equals the type's colour:
   grass (81, 84, 27), road (180, 146, 92); measured in the engine: (80.9996, 84.0005, 26.9996) and
   (179.9999, 145.9999, 91.9999). The minimap is untouched: `terrain_look.ron` was not changed and the
   minimap colours are pinned by the test.
3. **`terrain_readability.rs` passes** with the photo tiles added as two more grounds (12 grounds instead
   of 10, the pinned counts changed with them). Smallest mean dE of any unit against grass 15.0 and
   against the photo grass 15.0, road 32.3 and photo road 32.3.
   **Measured with the repeat fix applied** (a later round of this PR; the first round fed the bare tile at the 128 px mip): the tiles enter the test at the 256 px mip (32 px per metre, the density of the generated looks; the closest zoom shows the full 128 px per metre, finer grain and not a wider spread), every texel scaled by step 1 (the ratio of another texel's luminance to the mean, at amount 0.8) and by step 2 (plus or minus 10 %, taken uniform, wider than the shader's value noise); step 3 only moves texels. Result: all six tests pass. Mean dE as above (photo grass 15.0, photo road 32.3). The lowest 5th-percentile texel dE of any unit (limit 8): grass 13.5, **photo grass 12.7**, road 29.8, **photo road 27.9**. So the fix widens the spread a little and stays far from the limit. Gap: the real shader's value noise and the step 3 blending are not simulated texel for texel.
4. **No tile grid at default zoom: not visible in the picture, with step 3 of the repeat fix.** See
   "The repeat fix" and `photo_nofog_zoom_0.3.jpg`. This is one viewer's reading plus the measure below.
5. **Bench flight: see "Bench".** GPU p99 1.93 ms (budget 2.0, met by 0.07 ms); the frame p99 budget of 6 ms is
   **not met**, but it is not met with the switch off either on this run (6.14 and 6.24 ms), see the caveat.
6. **512 against 1024 at the closest zoom: see "512 against 1024".**
7. **Switch off, picture bit-identical: yes, measured.** Three scenes (close, mid, far; all six terrain
   types in a mixed pattern with relief, so every border pair is in them) rendered on the GTX 1650 (DX12) by
   an unchanged `origin/main` (b0b3d760) and by this branch without the switch give the same SHA-256 per
   picture: close `d7af807c...d689`, mid `07864d3a...90c3`, far `a2735d10...c804` (a scratch test, not
   committed; same code in both trees; **a one-off, not a committed guard**). The committed guards are: the existing golden screenshot tests, which CI runs on the software adapter with the switch off (they were not run locally, see the gaps), and the unit test without_a_set_or_a_terrain_layer_nothing_is_mapped_and_photo_is_off (no set gives photo_on = 0 and no layer mapped, so the shader takes the old path; the 1 x 1 dummy array is created in that case). No golden file or `*.expected` was touched
   (`git diff origin/main --stat` lists no `golden`, `assets/scenarios` or `sf_sim` path).

## The tiles

* Source 2048 px, scaled to 1024 with a box filter in linear light (512 for the comparison).
* **Relief baked in:** normals from the (wrapped) height map, one light from the upper left, 45 % of the
  difference from flat shading. The engine reads base colour only; this puts a little shape in the colour.
  Its direction is fixed in tile space, while the game light is one directional light; at 45 % that
  has not shown as a wrong-way shadow in the screenshots, but it is a known compromise.
* **Contrast cut to 75 %** about the mean (the photo is busier than the muted 11.6e palette) and the
  mean graded onto the colour of the type. Grading is a per-channel gain, so the hue of the photo
  (brown-green) moves to the olive of 11.6e; the grass looks like the old grass with grain.
* **Edges tile:** the seam between last and first column (and row) differs by 3.71 / 3.63 against 3.83 / 3.83 between neighbouring ones for grass, 4.21 / 4.08 against 4.20 / 4.28 for road
  (script check: at most 1.5 times; test `the_tiles_tile`). The source assets tile as delivered.
* Time: one script run for both tiles takes about 11 s.

## The repeat fix

The tile is 8 m (`tile_m`), a texel is 0.78 cm at 1024 px. A top-down orthographic view of open grass,
16 px per metre (one repeat is 128 px), is high-passed to features of about 0.4 to 1.5 m and its
autocorrelation is read at one repeat and at shifts that are no repeat (`the_repeat_fix_takes_the_grid_out_of_the_grass`).
"Grid strength" is the correlation at a tile shift minus that at other shifts: 0 = no repeat, 1 = exact.

| Variant | Correlation at a repeat | Other shifts | Grid strength |
|---|---|---|---|
| bare tile | 0.998 | 0.174 | 0.824 |
| step 1: second sample at 0.137 x the frequency (one repeat per 58 m) modulating the luminance, amount 0.8 | 0.411 | 0.083 | 0.328 |
| step 1 + 2: plus value noise on the colour, one lattice point per 24 m, plus or minus 10 % | 0.410 | 0.083 | 0.327 |
| **step 1 + 2 + 3: plus patches, random offsets of the tile changing over a slow noise (12 m), two blended** | 0.097 | 0.028 | **0.069** |
| (the generated 128 px look, for reference: exactly 4 m periodic, but very low contrast) | 0.998 | 0.203 | 0.796 |

* **Step 3 was needed.** Step 1 alone leaves a correlation of 0.41 (the grain of the base tile still
  repeats every 8 m). Step 2 changes nothing on this measure (it is cheap, and moves the overall tone
  slowly; not measured as a picture). Step 3 takes it to 0.097.
* The bar in the test, grid strength below 0.10, was **chosen after this measurement** (not from a study
  of viewers); the generated look has the same exact repeat at 0.80, and is not seen as a grid because of its low contrast. Do not read the bar as a perception limit.
* Step 1 first used a per-channel ratio and the blue channel of the grass fell from 25.4 to 18.7 (the mean
  colour moved); it now uses the ratio of the luminances, and the on-screen mean is (76.9, 80.0, 25.4)
  against 76.5, 79.7, 25.4 for the bare tile. (The stored colour is 1.06 x what reaches the screen,
  see `terrain_look.ron`.)
* Blending two offsets lowers the contrast where they overlap (ghosting of the grain); not measured
  separately. The road, which has stones, would show it more; its repeat was not measured (grass only).
* Pictures: `docs/screenshots/wp11.10-0/`.

## Screenshots (`docs/screenshots/wp11.10-0/`)

Real game window (`sf_game --unit-display models`, GTX 1650, DX12; JPEG quality 84, each under 250 KB) on the generated 256 x 256 cell map, not
`m1`: **`m1` has no road cells** (its terrain layer holds grass, water, rock and ore), so a road tile cannot
be seen on it; grass on `m1` was checked by running the game on it.
The tick is in the top bar of each picture (the sandbox stands still; ticks 9 to 33 differ because
of when the shot is taken).

| File | What |
|---|---|
| `photo_nofog_zoom_0.12.jpg`, `_0.3.jpg`, `_1.jpg` | photo tiles, close (0.12), default (0.30), far (1.0); Veyran tanks of set v5 on the road |
| `generated_nofog_zoom_*.jpg` | the same without the switch |
| `photo_fog_zoom_*.jpg`, `generated_fog_zoom_*.jpg` | with the debug fog (`--debug-fog`), at the Meridian base with three Meridian v5 tanks; at far zoom most of the map is shroud (black) |
| `tile1024_closest.jpg`, `tile512_closest.jpg` | the closest zoom (0), 1024 against 512 px tiles |

What they show: the photo grass and road read as the same colours as the generated ones (same mean) with fine
grain; the road/grass border keeps the existing four-cell ramp (it fades, it does not follow the stones); fogged ground still reads; no grid at the
default zoom. The 11.8-0 tank was not used (no model of it in the tree at the base this was built on).

## 512 against 1024

At the closest zoom (`tile1024_closest.jpg` against `tile512_closest.jpg`, same camera and scene), the mean
absolute difference per pixel is 1.4 of 255 over the whole picture. The 1024 tile has slightly crisper
gravel edges on the road and fibres in the grass; at the camera's closest zoom the difference is small. Memory
(GPU bytes with the full mip chain, `BaseTexture::gpu_bytes`): two 1024 tiles are 11.2 MB, two 512 tiles 2.8 MB.
For the six types plus ore levels (9 tiles) that is about 50 MB against 13 MB, as the plan estimated. A
decision needs a closer look by a person; this page does not make it.

## Bench

`sf_demo --bench` (the M0 flight: 5,000 wanderers, 75 s, 1920 x 1080 borderless, no vsync, release, GTX 1650)
against `sf_demo --bench --terrain-photo`, alternating off, on, off, on. Files:
`docs/bench/terrain-photo-2026-12-01-{off1,on1,off2,on2}.json`. Build: release of this branch.

| | off 1 | on 1 | off 2 | on 2 |
|---|---|---|---|---|
| frames in 75 s | 20,517 | 18,649 | 20,437 | 18,695 |
| frame ms p50 / p95 / **p99** / max | 3.81 / 5.52 / **6.14** / 17.95 | 4.34 / 5.98 / **7.20** / 18.03 | 3.83 / 5.56 / **6.24** / 17.57 | 4.30 / 5.92 / **7.10** / 17.98 |
| cpu ms p99 | 5.86 | 6.79 | 5.93 | 6.68 |
| gpu ms p50 / **p99** / max | 0.516 / **0.816** / 0.857 | 0.952 / **1.933** / 2.069 | 0.517 / **0.817** / 0.860 | 0.954 / **1.933** / 2.073 |
| peak GPU memory in use (whole GPU, nvidia-smi, every 2 s) | 226 MiB | 482 MiB | 226 MiB | 482 MiB |

* **Cost of the switch:** about +1.0 ms frame p99 (6.2 to 7.1 to 7.2), +1.1 ms gpu p99 (0.82 to 1.93). The worst phase is `close_up`
  (frame p99 4.5 to 7.6 ms): the view where one tile covers the most pixels, and the shader takes up to four
  samples per photo pixel, times four at a border.
* **Budget** (GPU p99 at most 2 ms, frame p99 at most 6 ms): GPU p99 met (1.93, with 0.07 ms to spare, both runs). Frame
  p99 **not met**, and not met with the switch off (6.14, 6.24), so this run cannot say if the budget is met on a quiet
  laptop. The old quiet-laptop plain run (`plain-2026-10-28.json`) gave 3.99 ms at an older commit.
* **The laptop was not quiet.** During all four runs another builder's runaway `screenshot-*.exe` test process
  (about 100 % of one core since 06:38) was running, cargo was alive (idle) and another builder's Blender was started during the runs; the CPU load read 2 to 25 %
  before and after each run (the table's cpu p99 5.9 against 4.2 in 28-10 is on that side). The alternating order
  keeps the off-and-on comparison fair; the absolute numbers are not the quiet-laptop numbers. **A re-run on a quiet laptop is still OPEN
  (it was not quiet again later: PID 22512, a hung test of another builder, still runs) and is needed before the budget is called met.** Mains power and the Windows GPU setting were not recorded (the adapter in the JSON is the NVIDIA card).
* **VRAM:** the whole-GPU figure rose by 256 MiB (226 to 482) in both on runs. The tiles are 11.2 MB (two 1024
  tiles with mips); 256 MiB is a round number that looks like an allocator block (the renderer sets no memory_hints; wgpu 30 grows its blocks from 128 to 256 MiB), so the step is probably that and not the tiles. **Unverified**: neither Device::generate_allocator_report() nor a run with MemoryHints::MemoryUsage was done. The 2 GB budget is
  untouched either way.

## What this spike does not do (gaps)

* No texture-following borders: grass to road still uses the 4-cell ramp with its wobble (11.10c).
* Water, rock, ore and bridge are generated; no ore fill blend.
* No normal maps, the relief is baked at 45 % in tile space only.
* The road's repeat was not measured, and the pictures show the road on one view only.
* `m1` has no road; the road is seen on the generated map.
* The GPU tests of this PR (`terrain_photo.rs`) pick the software adapter like the other screenshot tests. On this
  Windows PC the software adapter (and the Vulkan adapter probe) does not return for any terrain screenshot test,
  also not for `terrain_types_screenshot` with the unchanged shader of `origin/main`, so locally they ran with
  `SF_HW_GPU=1` (DX12 hardware, an escape hatch of the test file). The existing golden screenshot tests were not
  run locally for the same reason; CI runs them.
* The PNGs are 1.8 and 1.9 MB each; PNG, not compressed GPU textures (the engine has none).

## WP11.10a: the other land types and the ore levels (02-12-2026)

Still behind `--terrain-photo`; the default picture is untouched. Numbers measured on this PC (GTX 1650, DX12 for
the GPU tests via `SF_HW_GPU=1`, documented in `docs/conventions.md`; CI runs them on the software adapter).

### Tiles and sources (licences read on the asset pages and https://polyhaven.com/license, 02-12-2026: CC0)

| Tile | Source | Author | Output SHA-256 (1024 px) |
|---|---|---|---|
| grass, road | unchanged from 11.10-0 (the script gives the same bytes: 11.10a did not touch them) | | `6b58c9a9...72f1`, `3d245e80...7b87` |
| rock | Poly Haven "Rock Boulder Cracked", https://polyhaven.com/a/rock_boulder_cracked | Dario Barresi, Dimitrios Savva | `8f65649f...dd9a` |
| bridge | Poly Haven "Wood Floor Deck", https://polyhaven.com/a/wood_floor_deck | Dimitrios Savva | `1d1df675...2425` |
| ore_0 to ore_3 | Poly Haven "Red Laterite Soil Stones", https://polyhaven.com/a/red_laterite_soil_stones | Amal Kumar | `cd5a8b6c...a7e5`, `9d1cffc9...6b7c`, `c9c3f99b...bcc985`, `ce834fb4...d81c` |

Full hashes, inputs and the changes: `tools/terrain/README.md`, `assets/LICENSES.md`, `the_shipped_tiles_are_the_ones_the_script_makes`
(a flipped bit or a changed script fails it). One script run for all eight tiles took 44 s on this PC.
Rock first came from "Rock Ground 02", which is gravel with grass tufts next to the grass, and was dropped for
the cracked boulder surface (the look says cracks). The bridge is **not** a model: it is an ordinary layer of the
ground array (look `Planks`, flat), so it gets a tile. Water stays generated.

* The bridge tile is converted to luminance before grading: with the per-channel gain of the other tiles the dark
  plank gaps of the varnished source came out purple.
* Two runs of the final script gave the same bytes for all eight tiles (compared by SHA-256 with the committed files; grass and road equal
  to the 11.10-0 hashes, which is also the proof that nothing about them moved).

### Ore: four tiles, not two (decision)

The engine already has one ground layer per fill level (`terrain_look` level layers), so one tile per level maps with no
shader change. Two tiles (bare and full) blended by the fill would need a new shader path (11.10c lists "ore fill
blend"). Measured on the shipped tiles (one-off, a scratch script that blends `ore_0` and `ore_3` in sRGB bytes at the
fill of levels 1 and 2, 33 % and 66 %):

| Level | Distance of the blend's mean to the level tile mean | Fleck-bright share of texels, blend | Four tiles |
|---|---|---|---|
| 1 | 11.2 | 0.0 % | 4.0 % |
| 2 | 6.2 | 2.7 % | 8.6 % |

The mean would be near enough; the blend loses the flecks, which are what tells a full field from a half one (a faded
fleck instead of fewer flecks). Cost of four tiles: four 1024 px tiles with mips are 4 x 5.6 MB = 22 MB of GPU memory
against 11 MB for two; with the other four tiles the eight tiles are about 45 MB (8 x 5.6 MB, arithmetic from the per-tile size in `docs/conventions.md`, not measured on the GPU; the
11.10-0 estimate said 50 MB for nine). The six new PNGs add 12 MB to the repository (11.9 MB) (unfiltered 8-bit RGB, 1.1 to 2.3 MB each;
a filtered writer would be smaller, but would move the hashes of grass and road and the writer belongs to 11.8a's refactor).

How the ore tiles are made: one ground (stones in red soil); the highest stones of its height map take the fleck colour
of `terrain_look.ron` (226, 138, 66), 0, 4.5, 9.8 and 15 % of the area for levels 0 to 3 (`ORE_MAX_FLECK_AREA` 15 %
times `flecks_percent` (0, 30, 65, 100 when the tiles were built; the generated look uses 0, 33, 66, 100 since WP11.11j4a and the tiles are not regenerated); each level a superset of the one before); each tile's mean is graded onto the
**minimap colour** of its level, so `terrain_look.ron` and the minimap are unchanged. No random numbers.
Fleck-bright share (red at least 190 and 1.5 times the green) of the shipped tiles: 0.0, 3.97, 8.64 and 13.2 %
(`the_ore_tiles_gain_flecks_with_the_fill_level`, bar: a rise of 3 points per level and none at level 0). The plain ore
layer (a map without ore state) takes the tile of level 3, whose minimap colour equals the type's `minimap` (130, 76, 44).

### Numbers per tile

| Tile | Mean distance to its minimap colour | Seam / neighbour (x, y) | Grid strength, bare | Grid strength, shipped fix | Smallest mean dE of any unit | 5th-percentile texel dE (limit 8) |
|---|---|---|---|---|---|---|
| grass | 0.00 | 3.71/3.83, 3.63/3.83 | 0.824 | 0.045 | 15.0 | 12.7 |
| road | 0.00 | 4.21/4.20, 4.08/4.28 | 0.896 | 0.075 | 32.3 | 27.9 |
| rock | 0.00 | 6.33/5.87, 5.11/5.27 | 0.930 | 0.037 | 20.8 | 12.2 |
| bridge | 0.00 | 2.29/2.21, 6.64/5.52 | 0.816 (1) | **0.188** (known miss) | 17.5 | 16.5 |
| ore_0 | 0.00 | 4.98/5.23, 4.89/4.98 | 0.939 | 0.026 | 19.2 | 16.6 |
| ore_1 | 0.00 | 5.65/6.08, 5.26/5.30 | 0.894 | 0.010 | 24.8 | 21.8 |
| ore_2 | 0.00 | 7.00/7.11, 6.99/7.15 | 0.844 | 0.024 | 24.1 | 19.3 |
| ore_3 | 0.01 | 8.39/8.67, 9.04/9.58 | 0.839 | 0.042 | 24.9 | 17.8 |

(1) Measured with the plank controls that the first version of the test used; since the fix round the bridge is measured
like every other tile, and CI prints its bare value next to the 0.188.

The distances are in the test output of `each_tiles_mean_is_within_40_of_its_types_minimap_colour_and_the_minimap_is_unchanged`, whose
bar is now 0.5 (was the review note N5 of #182: the bar pins the real value, not 40). The readability numbers are the
photo rows of `terrain_readability.rs` (18 grounds now, the repeat fix applied at the 256 px mip as in 11.10-0; all six tests pass).
The four ore tiles are 18.9, 29.1, 40.2, 14.1, 27.2 and 13.1 apart as tile means (`each_tiles_mean...` pins at least 13).
The level pairs 1/2 and 2/3 are the closest (14.1 and 13.1): that is the look's own minimap spacing, which this WP does not change.

### Repeat fix: patch size 12 m to 8 m

With the shipped 12 m patches (11.10-0) the road, which 11.10-0 did not measure, kept a grid strength of **0.115**
(bare 0.896), above the bar of 0.10. With `patch_cell_m` 8.0 the same test gives 0.075, and grass moves from 0.069 to 0.045
(the 11.10-0 tables above keep the 12 m numbers). All tiles except the bridge are below 0.10 (largest 0.075).
**Known miss: the bridge reaches 0.188** with the same measure as every other tile. A first guess was its planks (12
across one tile); measured against controls at whole plank shifts (32, 64 and 96 px) it gives 0.179 against 0.188 with
the usual controls, so the plank period does not explain the number. The cause is not found. The test measures the bridge
like every other tile and holds it to a bar of 0.20 only so that it cannot get worse; that bar is not a pass. **11.10b must
close this gap, or Tijmen must accept it, before the photo look becomes the default.** Bridges are narrow decks, a few cells long; 11.10b should decide if the bridge shader path needs patches off.
The screenshots show how it looks.

### Screenshots (`docs/screenshots/wp11.10a/`)

Real game window, release build, `--terrain-photo`, GTX 1650 (DX12); JPEG, each under 250 KB; the tick is in the top bar of each
picture. The sandbox scenes stand still or move little, so ticks differ.

| File | What |
|---|---|
| `all_types_close_zoom_0.12.jpg`, `_default_zoom_0.3.jpg`, `_far_zoom_1.jpg` | `--sandbox --harvest`, shot at tick 600: grass, road, rock, water, the bridge, close, default and far zoom. (Ore is not in view; see below.) |
| `ore_close_zoom_0.12.jpg`, `ore_default_zoom_0.3.jpg` | map `m1`, one ore field (plain ore cells, so the full level 3 tile), focus 110,263 |
| `rock_close_zoom_0.12.jpg` | map `m1`, one rock block, focus 175,252 |
| `bridge_close_zoom_0.12.jpg` | `assets/maps/terrain_costs`: the bridge over the river |
| `m1_far_zoom_1.jpg` | map `m1`, the whole map (review nit N4) |
| `ore_levels_topdown.jpg` | the four ore tiles, top down at 16 px per metre as the test `the_repeat_fix_takes_the_grid_out_of_every_tile` renders them (`SF_SAVE_SHOTS`), levels 0 to 3 |

What they show: rock is a cracked grey surface that fades into the grass over the usual four-cell ramp; ore is a copper-brown
gravel with bright stones; the four ore levels are plainly different: bare dusty rose ground, a few flecks, many flecks, a field
full of them. The bridge reads as dark red-brown timber with visible grain, but it is blurred by the ramp to the water on both
sides, and the plank lines are faint at close zoom: the plank pattern of the source (12 planks across one 8 m tile) and the patch
blending of step 3 do not make crisp deck planks. **Not shown, a gap:** the ore fill levels inside the running game (no screenshot
scene I used gives a harvestable field with levels in view); they are shown top down only. A person's look check is still open.

### Review nits of #182

* N1 (`terrain.wgsl:170` inner `let k`): not in the code at this base; `sample_layer` has one `k` (line 160).
* N3 (`32.2` for `32.3`): the page says 32.3 at this base.
* N5: the minimap-distance bar is 0.5, see above.
* N6: the Rust offsets (128, 192) were already pinned; the WGSL side is now pinned too (the last two members of
  `TerrainParams` in the shader, `the_params_struct_has_the_layout_of_the_shader`).
* N7: `SF_HW_GPU` is documented in `docs/conventions.md` (testing section).
* N2 (the uniform mean sample) and the quiet-laptop bench stay for 11.10b.

## Next

11.10b makes the switch the default and re-pins the goldens, with a bench on a quiet laptop (see above); 11.10c does
the borders, the ore fill blend and the shore.
