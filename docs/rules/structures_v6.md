# The v6 player structures: the state harness (WP11.12l-0)

Presentation only; nothing here touches `sf_sim`. Code: `tools/sf_model_gen/src/v6/structures/`. Numbers:
`assets/design/structures_v6.ron`. Tests: `tools/sf_model_gen/tests/structures_v6.rs`.

## What a structure is

A structure is a **recipe**: a function of the level of detail, the **wear** (0 whole, 1 damaged, 2 heavily damaged)
and a **bare** flag (under construction) that returns

- its body (kit pieces in the kit's materials, no team colour),
- its team candidates, in the order they are switched on, each one panel,
- its anchors: `fx_*` (smoke, fire) and `light_*` (lamps),
- its scars: centre and radius of every hole its wear opened.

The recipe opens its own roofs (`RoofSpec.holes` of the kit) and breaks its own fittings, so a damaged roof loses
whole tile rows and shows rafters and underlay; the harness never digs holes into finished geometry.

Records (`records` in the RON): construction center 4x4 (kind 0, slab), refinery 3x4 (kind 2, earthwork), barracks
2x3 (kind 3, earthwork), vehicle factory 3x4 (kind 4, slab). A test checks the footprints against `unit_defs.ron`.
One cell is 4000 mm.

## The states

| State | Made from | Rule |
|---|---|---|
| finished | wear 0 | team candidates on until the record's aim |
| foundation | no recipe body | a concrete slab with formwork and rebar, or a graded earth pad with pegs and string lines; setting-out stripes as team; anchors on the ground |
| scaffolding | wear 0, bare | cut level at `scaffold_cut_permille` of the finished roof level, cut walls capped; poles (level 2 keeps the four corner poles, so the scaffold is as high at every level), one ledger (near only), planks; toe boards as team; no lamps |
| damaged | wear 1 | a front corner of the first volume blown out (`states::breach_cells`, not at level 2), a small heap of rubble under it, rafters where the roof is open; soot round every scar and under the break; team there burnt (`arch_dark`); lamps kept |
| heavily damaged | wear 2 | broken off in slants inside the volumes only (`states::break_cells`), capped; the first cells of the first volume keep their roof, the yard is not cut; rafters, fallen or broken off; rubble inside, spilling `spill_mm` past the walls; no team boards on it; lamps dropped |
| ruin (generator only) | wear 0, for the lines of its walls | built new: "The cold ruin" below; no team, no lamps; not written to the set yet |

The roof level is the height under which half of the top-down area of the upward faces above 100 mm lies.

**Caps.** A cut keeps what lies below the plane. Every cut face that looks away from the nearest *heart* (the
middle of a volume of the building: `Built::hearts`, one per hut or wing; the middle of the body's hull when the recipe
gives none; the outside of a wall) gets a strip `max(cap_mm, wall.thick)` (400 mm, the kit's wall) wide in the plane, towards the inside, in its own material, so a broken wall
has a top. Faces within about 30 degrees of flat get none, and the inner face of a wall gets none (its outer face's
cap covers it, so no two caps fight).

**The damaged states (WP11.14l-4).** Numbers in `states.wreckage`. Along the longer side of a volume the break runs up and
down from cell line to cell line between the `heavy_jag_permille` shares of its wall's height; across it falls by
`lean_permille` towards the front, so the camera looks in. Each cell is one slanted plane in whole numbers, and neighbours
meet on the cell line, so there is no step and no open wall end. Level 2 takes one slope per volume. A recipe says where its
gable roofs stand (`Built::frames`): there the dark sheet under a roof hole is dropped and rafters stand where the roof is
open, up to `rafter_proud_mm` over the break, or lie fallen from the wall top into the shell. The rubble is the mound, the
shards, the lumps and the beams of `ruin_models.md` (`ruin::rubble_bed`), in the recipe's own materials when it names them.

- **Vaults** (`Frame::vault`: factory halls, power plant, radar hut): rusty steel ribs every `rib_pitch_mm` with purlins
  between neighbours that stand; an arm whose wall is gone may lie bent in the shell. The kit's own ribs go, since they
  are hidden. The gables show brick on the inside too, and an open hall has a concrete floor.
- **Rubble per volume** falls with its share of the ground area. Towards another volume it spills a quarter of the gap
  when that gap is 800 mm or wider (the alley of the barracks), else as elsewhere.
- **Timber** (`wreck: Timber` on the record: the barracks): `wreckage.timber` in place of `heavy`, earth in place of brick
  dust, and `sheets` rusty roof sheets per hut leaning on or hanging from the walls. The first hut keeps a piece of roof
  over its kept cells.
- **Teeth** (heavily damaged, level 0): wedges of the wall's own material on the broken tops (`tooth_mm`, planks
  `splinter_mm`), only where a wall top lies in the break.
- **Torn silos and tanks** end in one ragged rim (`yard.silo`: `teeth`, `tooth_mm`, `rim`), inside and outside; no loose
  blocks stand on it. The teeth differ in width and height, and on the side `dip_at` the wall is torn `dip_mm` deeper. The
  three sizes in the set give three different rims.
- **Fixtures** (`Built::fixtures`: the radar's dish, radome and flag pole, the flag poles of the factory and the refinery)
  are never sliced by the breach: one stands whole where the ground or roof under its foot does, else it is gone.
- **Damage smoke and fire** (`fx_smoke*`, `fx_fire*`) stand on the wreck, at the same place at every level. The harness sets
  an anchor `anchor_mm` over the surface under it when it belongs to a hole in a volume, hangs more than `anchor_far_mm`
  over the ground, or is covered from nearer than that. In a torn silo they stand over its floor.
- **Owner**: every damaged and heavily damaged state keeps `team.floor_permille` at every level, on standing parts: the
  factory's generator, the power plant's first barrier and the radar's sandbag wall carry a cloth at wear 2.
- Level 2 of the heavily damaged state drops the faces that lie on the ground looking down.

**Soot** is painted per texel. `states::spots` gives a state's soot: a ball round every scar (`char_permille` at the
centre, none at the reach) and, for a break, a band (`char_permille` at the plane, none `break_band_mm` below). A
triangle a spot touches is charted for that state alone and its texels are darkened by the strongest spot; every
other triangle is shared with the other files. Debris and rubble chunks carry their soot as the triangle's tone,
written as `COLOR_0` = tone / 1000 (`soot_permille`); the engine multiplies it in.

## Team colour

- Each record has an aim (`team_aim_permille`, 85-90: the factory 85, because its vault tarps and bands reach 81-84
  and the aim was set just over what its candidates give; the others 90); the finished model of every structure, at
  every level, must land in `team.band_permille` (50-150) of the top-down view (highest triangle per pixel). Every
  other state keeps at least `team.floor_permille` (2: one marker on a foundation) and at most the band's top. The fit
  switches candidates on for the finished and the damaged state until the aim, for the others until a quarter of it;
  it stops early when the candidates run out, which they do for every damaged state (measured damaged shares: center
  52/54/46, factory 44/52/36, barracks 39/44/26, refinery 67/71/80: wear drops tarps, vault bands and the cloths) and
  for the refinery's finished model (68/71/80 under its aim 90). (Re-pinned in the 11.12l-2 look round, decision Tijmen: muted
  team colour, a modest share; the old band 100-300 with aims 150-180 forced large saturated panels.)
- Every state file carries four small flat earth marks on the footprint's corners (`states::corner_marks`), so all five
  have the same ground extent and the game fits them to the footprint at the same scale.
- No connected team panel (triangles that share a corner) is wider than `team.panel_cap_mm` (1200) in its narrower
  direction.
- The painter paints a `team` surface as the team mask: alpha 0 over the material's grey, AO included. Every other
  texel is opaque.

## The shared image

The finished model and its four states are painted into **one** image: their levels are joined (a triangle with the
same corners, in any order, and material in several files is charted once), charted and painted with the props painter (AO, the
kit's layers, the team mask), and every file names the same PNG with its own texture coordinates. `paint.side` is
2048. Since WP11.12l-3 the PNG is written **once**, beside the five files, as `<stem>_basecolor.png`; each file's image
is `{"uri": "<stem>_basecolor.png"}` (no embedded copy). The engine reads it only when it loads a file by its path
(`sf_render::glb::load_glb_file`; a bare `.png` name, no separators, `..`, `:` or `%`: `sibling_image_name`), and
`sf_asset_check` does the same for a file it checks by path; from bytes alone (`load_glb`) an image URI is still
refused. Tests: `glb_texture.rs` `a_glb_read_by_path_takes_a_sibling_png_and_nothing_else`, `structure_upload.rs`
(five files by path, one upload).

## Not done here (gaps)

- (l2 update: the set has its first structure, see below; l3 and l4 add the others.) The harness is tested on `probe.rs`,
  a small plaster house on the barracks record, which has no look of its own.
- (l2: measured, five files upload one image, see below.)
- The asset checker's team-mask texel share (3-18 %) is measured per file on the shared image; a state with little
  team of its own (the scaffolding of the probe at 256 texels: 2.7 %) gets a warning.
- (l2: the ambient occlusion rule changed, see below.)

## Cloth, concrete and plate (WP11.12l-1)

Numbers: `cloth` of `structures_v6.ron` (pieces), `canvas.fold_*`, `concrete` and `plate` of `model_paint_arch.ron`
(painter). Code: `v6/structures/cloth.rs`, `v6/kit/arch_paint.rs`. Tests: `tests/structures_cloth.rs`.

- **Pieces** (kit materials only, own frame, y up, standing on y = 0, centred; every level a coarser form):
  `spans` (a canvas over 3 x 2 bays between timber poles, every bay a kit `sagging_sheet`), `draped_stack` (crates
  under a cloth: a sagging top and four skirts that flare out and hang in triangle-wave pleats to `hem_mm`; the
  skirts of two sides share their corner columns, so it is closed), `canvas_hut` (four plank walls, a ridge roof of two
  sagging canvas slopes with an eave, closed gables, the door in the +x gable, the flap, a ridge pole), `flap` (a canvas
  from a header, its inner lower corner tied up and aside by a rope). Levels: cells halve per level; level 2 of the
  hut is a closed block with a roof.
- **Canvas folds.** `fold_cell` x `fold_len` mm noise cells give a height field of long soft ridges: its slope lights
  one flank and shades the other (`fold_height`), its low parts are creases (`fold_depth`). Both 0 is the old canvas
  (pinned by measured values). This moves the painted canvas of the kit demo sheets and nothing that is pinned.
- **Concrete** (`st_concrete`, the foundation slabs and the Veyran walls): panels `panel_mm` x lift `lift_mm` with
  joints, a tie-hole grid, tone per panel and a broad cloud, rain streaks, specks, a damp foot.
- **Plate** (`st_plate`, `st_plate_dark`, the Veyran hulls and gantries): plates `plate_w` x `plate_h` with seams,
  a row of rivets `rivet_off_mm` inside every seam, tone per plate, rust, bright scuffs, rain streaks, a dirty foot.
  `st_trim` is the thin muted crimson of the Veyran base trim (plain).
- **Soot** (carried over from l0): `scar_reach_permille` 1600 -> 2200 and `char_permille` 160 -> 110, so the dark
  ring round a roof hole reaches further and is darker.

Gaps: the layers and pieces have not been seen on a real structure (l2..l4 do that); the fold relief is a shading
trick on flat triangles, not geometry; the hut's flap is not animated and not part of any state; the engine's sharing
of identical embedded images is still not measured (no structure of the set is in the game yet).


## The Meridian construction center (WP11.12l-2)

Numbers: `pieces` and `construction_center` of `structures_v6.ron` (all RON, pinned as literals), the material
`st_olive`, the record `construction_center` (tris re-pinned 5700/2000/420 -> 6100/2350/460: the plan's numbers were a
guess from before the kit; the wall with its windows and shutters costs 440 triangles at level 1). Code:
`v6/structures/pieces.rs`, `construction_center.rs`. Tests: `tools/sf_model_gen/tests/structures_center.rs`
(18 tests) and `crates/sf_render/tests/structure_upload.rs`. The plan file holds only a summary line for l2; this is the
construction center only (l3: factory and barracks, l4: refinery). Where the plan and the code differed, the code won.

- **Pieces** (reusable, numbers in `pieces`): `gantry` (timber A-frame legs with rungs and diagonals, box girder with
  chords, trolley, drum, cable and hook; `Crane::Fallen` has one leg standing and the girder on the ground), `mast`
  (four leaning legs, rings, diagonals at level 0, platform, whips), `dish` (a bowl of rings, feed horn at level 0, arm),
  `tank` (two capped tubes on cradles), `machine` (generator box on skids with exhaust and vents). Level 2 drops detail
  until each is a few blocks; triangle counts per level are pinned.
- **The center**: a farmhouse (tile roof, dormers, chimney, windows, door) with a brick annex carrying the dish, a
  concrete apron, the gantry over a draped stack, the generator, the tank, the mast, crates, sandbag runs and two
  floodlights. Team colour (look round): a banner on the front wall, three roof tarps on the front slope and two on the back, the
  team bay of the awning, then thin worn edge lines on the apron, in that order until the aim. `bare` (the
  scaffolding) builds only the walls and the apron, so it has edge lines and toe boards, no tarps. The look round also
  gave the house a tiled porch roof on posts, bare brick patches, sandbag walls at the front base, missing tiles on the
  whole roof, worn earth over the apron edges, an awning with crates and a table against the annex, and ribs, a
  muffler, a filler cap and bands on the generator and the tank (`st_olive` is now a `plate` surface). Anchors: `light_flood_*`, `light_gantry`, `light_door`, `fx_steam_0`, `fx_chimney_0` (named `fx_smoke_0` before WP11.12l-6).
- **Harness additions**: `Built.roof_level` (the recipe's own value when the measured median is wrong: measured 4900,
  the recipe's 4400 puts the scaffolding's cut at 2640 mm, between the ground lintels and the first-floor sills),
  `Built.volumes` (debris and rubble go inside the boxes of the house and the annex, never in the yard) and
  `Built.ground` (rubble rests on the apron).
- **Ambient occlusion** of a shared triangle is now cast against the geometry **all files that show it have**; a triangle
  charted for one file uses that file's whole level 0. The l0 rule (the first file that has it) left the shadows of the
  generator, the crates and the crane on the ground of the states that do not have them.
- **Charts**: the atlas builder (`paint/charts.rs::components`) gives coincident triangles (the same corners in any
  order, sorted before they are compared: a shared triangle and its soot twin of one state) a copy number, and `paint_set` gives every owner (shared, or one file
  alone) its own atlas node, so twins never share a chart and a coarser level's triangle picks its chart among its own
  node's. Without the node split a shared wall showed the heavy state's slanted soot band (the finished wall had a dark
  triangle; measured by clearing the heavy state's soot, the band was gone). The price: at 2048 texels the median density
  fell from 27 to 25 texels a metre and the charts fill 89.5 % of the image.
- **Image**: five files, one 2048 PNG (3.5 MB), joined triangles 11448 / 4855 / 1210, 22.3 MB of glb in the repository
  (l2; since l3 the PNG is one sibling file, 8.5 MB in all).
  The engine uploads it once (`structure_upload.rs`).

Literals still in `construction_center.rs` (not in RON, a gap for l3): the roof holes per wear, the window x positions
and the first-floor offset 1900, the chimney drop 500, the dormer position (560 per mille, -120), the roof overhang
400, the annex overhang 150, the stripe lift 18, the anchor offsets, the soot scars at the openings (wear 2), the dirt
run lengths. The tarp lift and slope fractions moved to RON (`tarp_lift_mm`, `tarp_slope_permille`).

Image sharing (done in WP11.12l-3, see "The shared image"): the center's five files and their one PNG are 8.5 MB in the
repository (1.47 + 0.17 + 0.49 + 1.38 + 1.34 MB of glb and 3.64 MB of PNG), were 23.1 MB. Measured: the PNG is
byte-for-byte the image each file embedded before, and every file's geometry chunk is unchanged.

Gaps before the look round (seen in `docs/screenshots/wp11.12l-2/`): seams and rivets are invisible at the concept camera (the plate layer has
no big surface here); the heavily damaged house is nearly black (the soot band and ball reach); the cut walls are still
straight capped slabs and the debris are v5-style chunks; the tarps are flat panels lifted off the slope, not cloth; the
foundation state has the harness's many setting-out stripes; the generator and the tank are olive blocks without
markings; the concrete apron still has visible rain streaks (depth 260 -> 150).

## The Meridian vehicle factory and barracks (WP11.12l-3)

Numbers: `yard`, `vehicle_factory` and `barracks` of `structures_v6.ron` (all RON, checked on load by `check_l3`,
pinned as literals in `tools/sf_model_gen/tests/structures_l3.rs`), the material `st_olive_dark`, the records
`vehicle_factory` (aim 100 -> 85, tris 4500/1600/380 -> 7000/2400/500) and `barracks` (aim 100 -> 90, tris
4600/1700/400 -> 6100/2400/500). The tris records were guesses from before the kit; the new values sit just above
the most expensive measured state (not always the finished model: the barracks' 6100 is set by its heavy state at
6033, and the damaged and heavy states of both pass the finished one at level 1) and under the kit budget
8000/2400/500. Code: `v6/structures/yard.rs` (shared),
`vehicle_factory.rs`, `barracks.rs`.

- **Yard pieces** (shared, `yard`): `vault_roof` (barrel vault of sheets with laps and holes cut per wear),
  `vault_ribs`, `roller_door` (slats, open per wear), `stack` (whole, short, or broken with the top lying beside),
  `upright_tank` (legs, dome, ladder), `pipe_run` (flanged), `hoist_beam`, `flag_pole` (pole and team cloth with
  folds), `sandbag_ring`, `duckboard`, `wire` (sagging), `flat`, `stain`, `dirt`, `log_stack`. Level 2 merges legs and
  drops plinths, caps and loose parts.
- **Vehicle factory**: two brick halls with barrel-vault roofs, a valley gutter, roller doors (one half open), windows,
  pilasters, hoists; behind them two stacks, two upright tanks and pipe runs; in front a concrete apron with ruts, oil
  and joints, a generator, a lying tank, crates, barrels, floodlights. Team, muted (85 aim, measured 81/84/82 permille):
  the flag, six vault tarps and a worn band in five patches along each vault front edge (each patch under the panel
  cap). The tarps and bands follow the level-0 vault polyline at every level (a coarser vault lies under it, and
  the same strip at every level takes the level-0 team charts; following the coarser vault, the checker saw 2.5 % team
  top-down at level 1, under its 5 %). Wear 1 opens vault holes and the door; wear 2 drops sheets into the halls and breaks the first stack.
- **Barracks**: two offset plank huts on sills with corrugated roofs and plank gables, porches, steps, stove pipes, a
  canvas tarp between the huts, an MG nest (sandbag ring, gun), a roof antenna with a small dish, a telegraph pole with
  wires, duckboards, mud, logs, crates, barrels and a floodlight. Team (90 aim, measured 93/97/67): the flag, four roof
  tarps, two of the three tarp bays, the nest cloth. A broken barracks seen from mid range drops its porch, steps,
  loose runs and piles and takes the far sandbag ring, to stay under 2400 triangles.
- **Harness additions**: `Built.standing` (what the scaffolding keeps whole above the cut: the factory's steel ribs and
  the barracks' studs and rafters) and `Built.rubble` (the debris and rubble materials of a broken state: brick, sheet
  and stone for the factory, planks for the barracks; the center keeps the default plaster, stone and tile).
- **Measured** (tests in `structures_l3.rs`): triangles factory 6982/2188/432 finished, heavy 6543/2303/440; barracks
  5813/2228/492, heavy 6033/2296/362; ground extent 12 x 16 m (factory) and 8 x 12 m (barracks) in every state and
  level (corner marks); 2048 images with 88.2 % and 87.4 % used, median 22 and 30 texels a metre; files 8.69 MB and
  8.12 MB per structure (glbs and image).
- The heavy break stays inside the halls and huts (`Built.volumes`): the second stack keeps its height minus
  `stack_loss_mm`, the upright tanks keep theirs.
- **Level drops of the broken states** (sweep #252 D9; pinned by triangle counts and
  `the_heavy_files_break_the_same_at_level_one_and_level_at_level_two`): the broken factory keeps its lying tank and
  pipe runs at level 0 only, drops crates and barrels from level 1 and the generator at level 2; the broken barracks
  drops porch, steps, gun, crates and barrels at level 1 and takes the far sandbag ring. The harness breaks level 1 with
  the same cells as level 0 (the cell that keeps its roof included) and level 2 every volume level at the mean of its
  cells (`states::coarse`), the kept cell too: measured highest point inside the volumes factory 5840 / 4200 / 3282
  (level 1 stands to the eave: the kept cell is not cut, its vault courses are gone with the wear-2 holes), barracks
  3838 / 3838 / 2040, refinery 6550 / 6550 / 3561.
- **Probe re-pin**: the probe stands on the barracks record, so the aim change adds a `team-mask` warning on its
  damaged state (measured: aim 100 gives the old list).

Gaps: the center's literals moved to RON in WP11.12l-4; the factory's and barracks' recipe literals listed by sweep #252 D4 are still in `vehicle_factory.rs` and `barracks.rs` (see the WP11.12l-4 PR); luminance against the sheets (R4) is not
measured; the barracks' finished team share at level 1 (97) is above its aim of 90 (inside the 50-150 band).

## The Meridian refinery (WP11.12l-4)

Numbers: `yard.silo`, `yard.conveyor`, `yard.crusher`, `yard.hopper` and `refinery` of `structures_v6.ron` (checked on
load by `check_l4`, pinned as literals in `tools/sf_model_gen/tests/structures_l4.rs`); the record `refinery` (aim 100
-> 90, tris 4700/1700/400 -> 6700/2400/450, just over the most expensive measured state). Code: the new pieces in
`v6/structures/yard.rs` (`silo`, `cone_band`, `conveyor`, `crusher`, `hopper_ramp`), the recipe `refinery.rs`.

- **The dock.** The sim's refinery (kind 2) has `exit_side: PosX`; `sf_sim::harvest` docks a harvester at the middle
  of `placement::exit_cell`, the cell next to the middle of the `+x` side: for the 3 x 4 footprint model (8000, 2000)
  (sim y is model z, docs/architecture.md section 5). The hopper is centred on z 2000 (`check_l4` refuses another
  centre) and its steel ramp runs down from the lip to the ground at the footprint's `+x` edge on that row, ruts on the
  apron leading to it (`the_dock_ramp_meets_the_harvesters_dock_row`). The sheet's guess of the ramp side was right; its
  hopper z range (2000..5400) was not on the dock row and was moved to 400..3600.
- **Body.** Two pale concrete silos with cone roofs on six legs and a ring beam, a ladder and a walkway; the two-storey
  plaster plant house on a brick plinth with a flat dark roof, parapet, two steel stacks and a fan box, a corrugated
  lean-to on its front; a crusher (frame, drum, flywheel, motor, chute) and a belt conveyor in a box truss from it up to
  the silos on a trestle; the concrete hopper with ore in it, a part roof and the ramp with rails, ribs and spilt ore;
  an ore heap, two lying tanks, pipe runs, crates under a camo net, barrels and floodlights on a concrete apron with
  ruts, ore dust (the blue-grey `st_plate_dark`: a new `st_ore` material would renumber the palette and move every
  structure's files), joints and worn earth edges.
- **Team** (aim 90, measured 68/71/80, all candidates on): the flag on the house roof, four roof tarps, a worn ring of
  eight painted segments at the foot of each silo cone (drawn on the level-0 cone at every level, so the coarser cones
  lie under it and the team charts are shared), the hopper roof's front edge, the cloth over the crates.
- **Wear.** 1: tears in silo 2 with ore at its foot, the belt hanging under the truss, one roof stack gone, a hole in
  the lean-to roof. 2: silo 2 torn open (60 % stands, a ragged rim of `yard.silo.teeth` teeth, dark inside), the conveyor bent down
  with its high end on the ground, both stacks, the walkway, the fan, the camo net and one floodlight gone. The harness
  breaks only the plant house (`Built.volumes`); the silos, conveyor, crusher and hopper keep their own forms
  (`the_heavy_break_leaves_the_yard_pieces_whole`: silo 1 whole with its cone, silo 2 at its kept share, the hopper
  unchanged, less than half the roof slab left, the conveyor's high end down). Bare: the house walls cut by the
  harness, the hopper, the crusher frame; the silos as legs, ring beams and staves to 60 % (`Built.standing`).
- **Level drops** (budget 2400 at level 1, 500 at level 2): the barrels are level 0 only; the lying tanks go at level
  2; the silo legs become one block and lose their ring beam at level 2, the crusher a plinth and its drum; a broken
  refinery at level 1 drops the heap's side chunks, the floodlight poles and the lean-to posts.
- **Measured** (tests in `structures_l4.rs`): triangles finished 6380/2208/408, foundation 382/298/82, scaffolding
  2482/1504/386, damaged 6488/2240/406, heavy 6649/2363/430; ground extent 12 x 16 m in every state and level; the 2048
  image 85.3 % used, median 26 texels a metre; six files 8.01 MB. Checker: no rule fails; the warnings are pinned
  (`team-mask` on the shared image, `team-mask-top` on the foundation, scaffolding and heavy states, `ground` for the
  kit door step).

- **Harness fix** (`states::broken`): the team candidates are cut by the cells the body is cut with at that level
  (before: always the level-0 cells, so at level 2 a roof tarp over the kept cell stood at 6290 mm over a house broken
  level at 3561, floating). Measured: of the 24 structure files only `meridian_refinery_heavily_damaged.glb` moved (the
  generator rewrote the others byte-equal); the center, factory and barracks have no team piece over a kept cell.
- **Numbers moved to RON** (sweep #252 D4 and the gap of l2): the center's remaining recipe literals (`detail`: roof
  holes, windows, floors, roof, porch, annex, banner, awning, table, anchors, soot) and the harness's foundation
  furniture, corner marks and build-state aim divisor (`states.site`, `states.build_aim_div`); every file byte-equal
  after the move (the generator rewrote all 24 unchanged), pinned by `the_center_detail_numbers_are_these` and
  `the_site_numbers_are_these`.

Gaps (refinery): the harness's earthwork foundation has no silo footings or dug hopper pit (the sheet asked them: a
harness hook would change the other structures' foundations); the conveyor is a straight box truss in a plane of
constant x; the pipes are two plain runs; the house break keeps one cell's roof by the harness rule; luminance of the
heavy state (R4) not measured.

## The Meridian power plant, radar and ore silo (WP11.12l-5)

Numbers: `power_plant`, `radar`, `ore_silo` and `yard.sheet` of `structures_v6.ron` (checked on load by `check_l5`:
ranges, indices, every placed piece inside the footprint, roof tarps on the roof; pinned as literals in
`tools/sf_model_gen/tests/structures_l5.rs`); the records `power_plant` (kind 1, 2 x 3), `radar` (kind 5, 2 x 2) and
`ore_silo` (kind 43, 2 x 2), aim 90, tris 8000/2400/500. Code: the recipes `power_plant.rs`, `radar.rs`,
`ore_silo.rs`; new shared piece `yard::ring_band`; `vehicle_factory::vault_strip` made public for the power plant.

- **Game data, checked** (`assets/config/unit_defs.ron`): none of the three has an `exit_side`, nothing docks at
  them, so no model point has to meet a sim cell. The power plant has `function: PowerPlant`; nothing in the renderer
  reacts to low power, so no lights-off state is modelled. The ore silo is storage only (no function). The engine
  reads only `muzzle` and `fx_` anchor prefixes (`sf_render::glb`), and nothing rotates the radar dish: the dish is a
  fixed mesh, its spin is a gap.
- **Power plant.** A brick hall under a corrugated barrel vault with a roller door; two upright cooling tanks and two
  brick stacks behind it, pipes, a lattice pylon with arms and wires, a transformer with fins and insulators behind
  barriers, an apron with ruts, stain, joints and worn edges, crates under a cloth, barrels, a floodlight. Team: the
  flag, vault tarps and band patches along the vault edge, ring bands on the tanks, barrier stripes, the crate cloth.
  Wear 1: holes in the vault, one stack shortened, a tank holed. Wear 2: the hall broken (vault area left less than
  half: `the_power_plant_breaks_the_hall_and_wears_the_yard`), a tank torn (`torn_tank`, WP11.12l-6; before only holed), the pylon bent (upper part turned), the
  wires gone. Bare: the vault ribs, stack stumps, tank staves and the pylon's lower part (`Built.standing`).
- **Radar.** A chamfered concrete bunker with buttresses, slits under hoods, a door with a team awning, a hatch and
  ladder, a radome and a dish on a pedestal on its roof; a lattice mast with whips; a plaster hut under a small vault
  with stove pipes, a radiator and a cable run; sandbag walls. Wear 2: the dish lies in the yard in front of the bunker
  (`fallen_dish_mm`, tilt and turn in RON; its lowest point on the apron, wholly past the bunker's break reach, so the
  harness does not cut it), the pedestal bare, the mast folded (upper part, whips shortened so nothing goes under the
  ground). Team: the flag, roof tarps, the awning, hut band patches and tarps, bunker stripes.
- **Ore silo.** Two refinery silos (`yard.silo`) with a walkway and rail between their tops and a top pipe, a plaster
  shed with a slab roof and a chute (`yard.conveyor`) from the shed to a silo, a tank, crates, barrels, a floodlight,
  ore dust on the pad. Wear 2: silo `torn_silo` torn open (staves to `torn`), the shed broken, the chute fallen.
  Team: the flag, shed roof tarps, the cone bands, the crate cloth.
- **Anchors** (pinned in `the_anchors_are_these`): `fx_chimney_i` over the stacks and stove pipes (`fx_smoke_i` before WP11.12l-6), `fx_steam_i` over the
  tanks, `fx_fire_tank_i` and `fx_fire_dish` and `fx_smoke_silo_i` in the broken states, `fx_dust_chute`, `light_door`,
  `light_shed`, `light_mast`, `light_flood_i`.
- **Measured** (tests in `structures_l5.rs`): triangles per state and level in `TRIS` (the most expensive: power
  plant heavy 5263/2281/488, all under 8000/2400/500); team shares per mille in `SHARES` (finished 68/65/104 at level
  0, all in 50..150); ground extent 8 x 12 m (power plant) and 8 x 8 m in every state and level; the heavy state's
  highest point inside the volumes per level in `HEAVY` (radar 7260 at levels 0 and 1 is the flag on the kept cell).
  Checker: no rule fails; the warnings are pinned (`team-mask` under 3 % of the texels on every image, `team-mask-top`
  on the build and broken states, `ground` on the ore silo for kit pieces a little in the ground (as the refinery),
  `lod-size` on the radar's heavy state: its level 2 bounds differ from level 0's; the cause is not measured apart).
- **Numbers moved to RON** (sweep #252 D4 and sweep #255 item 2): the factory's, barracks' and refinery's remaining
  recipe literals (`detail` blocks: hull, pilasters, plaster band, vent, band patches, gutter, frames, anchors, lifts,
  seeds, track links, cloth height; studs, porch, stove, board, mud, gun, nest cloth, antenna, wires, pole; plinth,
  parapet, lean-to, spill, walkway, heap, dust) and the shared crate-cloth sheet (`yard.sheet`, the barracks' nest
  keeps its own sag in `nest_cloth_sag_mm`). Every existing file byte-equal: the l3 and l4 hash pins pass unchanged;
  the literals are pinned in `the_detail_blocks_hold_the_old_literals`.
- **Factory level drop** (sweep #255 item 3): the heavy factory has no vault over the eave left at level 1 (measured
  area 0 against more than 0 at level 0, pinned in `the_heavy_files_per_level_of_the_factory_and_the_barracks`); kept as
  a documented drop, the files not moved.

Gaps (l5): literals still in the new recipes (the radar's awning offsets and radiator sizes, the fallen dish's post
filter, a few anchor offsets in `radar.rs`); the radar dish does not turn (no engine hook); no low-power look; the
cause of the radar heavy state's `lod-size` warning; seen in `docs/screenshots/wp11.12l-5/` (concept camera, zoom 12 and
30, five states each): the heavy power plant shows a thin dark arc of the kept cell's vault edge over the broken gable
(not traced to its piece), the heavy radar keeps its flag on the kept bunker cell and its fallen dish lies steep, the
team patches read stronger than the concepts' muted marks; image use and texel density of the three images not measured; luminance
of the heavy states (R4) not measured.

## Look round on the set (WP11.12l-6)

Numbers: `team.paint`, `power_plant` (`torn_tank`, `insulator_tip_permille`, `fin_span_permille`, `tank_anchor_mm`,
three band patches, tank rings in 8 segments), `radar` (`round_sides`, `radome_tip_permille`, `pedestal_tip_permille`,
`fallen_flag_mm`, `fire_dish_mm`), `ore_silo` (`shed_roof_mm`, `anchor_mm`), `refinery` (`cornice_mm`, `hatches_mm`,
`antenna_mm`) of `structures_v6.ron`, all checked on load. Tests: `tests/fast/structures_v6.rs`,
`tests/pins/structures_l5.rs` (`the_l6_numbers_are_these_and_checked`, `the_team_pieces_sit_on_their_carriers`),
`tests/pins/structures_l4.rs` (`the_team_rings_sit_on_the_silos`), `sf_game` `fx.rs`
(`the_damage_fx_takes_the_structures_own_damage_anchor_never_a_chimney`).

- **Where the team colour is made.** The game draws a structure's team marks in the shader's team-mask branch
  (`assets/shaders/scene.wgsl` `fs_main`): `mix(vertex x texel, mute(player) x luma(texel), 1 - alpha)`; the contact
  sheets are drawn by the same renderer (`sf_render` `concept_views`), the generator has no tint of its own. The
  world's `mute_team` (`light_look.ron`) serves vehicles and infantry too and is not touched. Before this round the
  painter wrote alpha 0 over flat grey on every team texel: a flat saturated rectangle.
- **Worn team paint** (`team.paint`, props painter `TeamPaint`, structures only: the props file has none and the props
  stay byte for byte): the mask is `strength` (780) on a clean spot, less in faded clouds (`fade_depth` 150 at most),
  0 in chips (`chip_from`), ramping up over `edge_mm` (45) from the panel's outline (edges no other team triangle
  shares) jittered by noise; the texel under it is the grey mixed toward a dusty undercoat (`carrier`), dirtied and
  streaked, and the shader multiplies the player colour by its brightness, so the mark carries the wear. A texel that
  is not chipped keeps a mask over 500, so the checker still counts it as team (alpha under 128).
- **The share** (`team_share`, top-down raster, the highest triangle per pixel is team) is geometric: the muting does
  not change it, and it counts only what faces up (an upright band adds 0). The band (50, 150) stays. That an upright
  team piece stays on its carrier is now its own test.
- **Identification** (`fast::structures_v6::every_pair_of_team_colours_stays_apart_on_every_structure`, pinned in
  `TEAM_DE`): the closest of the 12 pairs inside the two player-colour sets (`units.ron`, colour-blind set; the sets
  never mix) over the seven Meridian images, per light preset of `light_look.ron` with its grade, CIE76. A mark's colour
  is the mean of the shader's blend over all team texels of the image (`Lighting::mute_team`), times the light, then
  `sf_render::grade::grade`: not a rendered pixel; no haze, no bloom, no zoom. Measured 18-12-2026:

  | preset | sun-lit roof | roof in a structure's shadow | upright, out of the sun |
  |---|---|---|---|
  | neutral | 14.41 | 11.79 | 8.57 |
  | day | 10.67 | 8.66 | 5.81 |
  | overcast | 11.68 | 10.28 | 6.53 |
  | dusk | 10.94 | 8.57 | 4.53 |

  Without the grade: sun 14.41 / 12.78 / 13.14 / 13.14, shadow 11.79 / 10.72 / 11.91 / 10.89, upright 8.57 / 7.20 /
  7.99 / 6.29 (neutral / day / overcast / dusk). Every closest pair is on the refinery: vermilion against reddish
  purple (colour-blind set) or the standard blue against magenta.
- **Damage anchors**: chimneys are `fx_chimney_*`; the harness gives every damaged state `fx_smoke_scar` (its first
  scar, else the middle of its first volume) and every heavy state `fx_fire_break` when the recipe has none. The game's
  damage smoke takes the first `fx_smoke*` anchor, so it no longer rises from a chimney top. Not yet settled: the work
  anchors (`fx_chimney_*`, `fx_steam_*`, `fx_dust_chute`) are on the foundations and some scaffoldings too (and
  `fx_chimney_*` on the heavy power plant and factory), and `fx_fire_crusher` is on every refinery state, the finished
  one included; today only the heavy state emits fire, but a reader that takes `fx_fire*` as "burning" or a chimney
  as "working" must look at the state (to be settled in the anchor table, X3).
- **Fallen team boards** of the heavy states: on the first and last rubble heap of each shell, not on every heap.
- **Power plant**: wear 2 caves the vault in (no vault; before, `holes_2` took its sheets over the kept cell and its end
  trim stood alone, the thin arc over the gable) and tears tank `torn_tank.0` open (55 % standing), the other holed.
- **Radar**: the flag falls with the roof at wear 2 (it stood on the kept bunker cell, 2700 + 4500 pole = 7260 at
  levels 0 and 1, while level 2 cuts that cell to 1797: the `lod-size` warning); the torn cloth lies on the apron.
- **Ore silo**: the shed has a corrugated mono-pitch roof, not a flat black slab. **Refinery**: the plant house gets a
  corrugated eave skirt, two roof hatches and an aerial.

Gaps: the fallen dish still lies steep (a flatter pose does not fit the 2.2 m between the bunker and the footprint's
edge); the worn paint's undercoat is one colour, not the real surface under each mark; the dE test is a texel mean, not
a rendered pixel. Team identification under the graded lights does not reach the floors: 12 on a sun-lit roof holds
only under `neutral` (day 10.67, overcast 11.68, dusk 10.94), the owner's 10.5 in shadow only under `neutral` (day
8.66, overcast 10.28, dusk 8.57), and upright marks out of the sun do not tell the colour-blind vermilion from reddish
purple (day 5.81) nor, under dusk, the standard blue from magenta (4.53). Not retuned here (the marks are dark more
than muted: the undercoat under the paint); for the l7 look pass and the readability table (X1). The checker sees less
team from above than the generator's share (worn edge and chips at alpha 128 and up): the finished power plant (level
2, 4.66 %) and radar (level 0, 4.97 %) fall under its 5 % and carry `team-mask-top`; their numbers are pinned in
`sf_asset_check` `the_finished_v6_structures_show_their_worn_paint_from_above`.

## The damaged states in the set (WP11.14l-4, assets regenerated)

All seven `meridian_*` structures are rewritten (`sf_model_gen --set v6 --only structures`): five glb and one basecolor
PNG each. Measured by comparing the position and index data of the glb files before and after:

- **Intact, foundation and scaffolding keep their geometry.** The 21 files have the same positions and indices as before
  (every one compared); only the packing of the shared image and the texture coordinates changed, because the damaged
  states joined the same atlas. Their bytes and hashes moved for that reason alone (pinned in `structures_*`).
- **Nothing else in `assets/set_v6` changed** (git lists only the 42 structure files; the neutral heaps are the same bytes).

Triangles per level 0 / 1 / 2 (the aim in the record is the finished model's; every state fits the budget 8000 / 2400 / 500):

| Structure | aim | finished | damaged | heavily damaged |
|---|---|---|---|---|
| construction center | 7000 / 2400 / 500 | 6907 / 2388 / 475 | 7940 / 2346 / 473 | 6941 / 2304 / 447 |
| vehicle factory | 7000 / 2400 / 500 | 6982 / 2188 / 432 | 6969 / 2283 / 432 | 7765 / 2381 / 458 |
| barracks | 6100 / 2400 / 500 | 5813 / 2228 / 492 | 6573 / 2354 / 490 | 6303 / 2160 / 426 |
| refinery | 6700 / 2400 / 450 | 6432 / 2248 / 408 | 7109 / 2318 / 406 | 6986 / 2222 / 394 |
| power plant | 8000 / 2400 / 500 | 4377 / 1682 / 456 | 4970 / 1696 / 430 | 5456 / 2137 / 480 |
| radar | 8000 / 2400 / 500 | 3154 / 899 / 393 | 3581 / 916 / 381 | 4679 / 1496 / 392 |
| ore silo | 8000 / 2400 / 500 | 2860 / 798 / 268 | 3651 / 934 / 268 | 3988 / 1177 / 352 |

The aims were **not** raised: the tests now hold the finished model to its aim (and, for the center, to 95 % of it) and
every state to the budget. Four damaged or heavy states are over their record's aim (center 7940 against 7000, factory
7765 against 7000, refinery 7109 against 6700, barracks 6573 against 6100); the nearest to the budget are the center's
damaged state (7940 of 8000) and the factory's heavy state at level 1 (2381 of 2400).

Team share (permille of the top-down view), level 0 / 1 / 2, damaged then heavily damaged: center 52 / 55 / 54 and
19 / 22 / 22; factory 75 / 77 / 82 and 11 / 12 / 5; barracks 65 / 98 / 54 and 9 / 14 / 14; refinery 41 / 43 / 80 and
22 / 23 / 15; power plant 14 / 15 / 41 and 21 / 8 / 8; radar 18 / 20 / 57 and 7 / 9 / 9; ore silo 105 / 94 / 118 and
35 / 38 / 39. The floor (2) and the band's top (150) hold everywhere; the lowest is 5 (factory, heavy, level 2). The
finished models are unchanged (67 / 70 / 62 for the center).

Numbers moved in the RON (all pinned as literals): barracks `holes_2` (3600 -> 2700 and 2300 on the first two holes),
`fallen_turn` 16 (radar, was 48), radar `fallen_flag_mm` (900, 3300, 1900, 3750), `fallen_flag_up_mm` 700,
`fire_dish_mm` (300, -350), factory `machine_cloth_mm` (900, 1000, 250), power plant `barrier_cloth_mm` (900, 2200),
the record `wreck` (barracks Timber, the others Masonry), `yard.silo.teeth` 14, `tooth_mm` 520 and `rim`.

Asset checker (warnings only, no failure): new in the lists are `team-mask-top` on the center's finished model and
`lod-size` on the damaged refinery; the factory's damaged state lost its three `team-mask-top` warnings. The full lists are pinned in the `the_engine_loads_the_files_and_the_checker_lists_its_warnings` tests of the four pin files.

Size in the repository: the 42 files are 54.34 MB, were 51.40 MB at the base (+2.95 MB, measured by file size).

Known gaps: the window panes of a wall cut by a slanted plane are cut diagonally (a pane that is half there); the
refinery's heavy state still reads as a tall slice of a house; the radar's flag cloth and the dish read partly as cloth at
zoom 0.12; the flame in the power plant's torn tank is partly hidden by its rim; the damaged radar's smoke stands over
the roof hole. By level: only the teeth and the steel ribs are level 0 only. The heavy state at level 1 breaks in the full
jagged cells and has rafters every 3000 mm; its rubble heaps and roof sheets exist at all three levels. The break is one
slope for the damaged state at level 1 (level 2 has no break) and for the heavy state at level 2; the damaged state's
rafters are level 0 only.

## The cold ruin (WP11.14l-5)

Code `structures/remains.rs`, numbers `remains` in the RON, tests `tests/fast/structures_remains.rs`. What a destroyed
structure leaves, in place of the neutral heap of its footprint. The construction center, barracks, vehicle factory, power plant, ore silo, radar and refinery have a yard; their ruin files
are written to `assets/set_v6` and the game draws them (`destruction.md`, "A ruin by structure").

- **Built new, not cut.** `wall_lines` asks the finished building where most of the outward wall of each side of a volume
  lies and of what material; where only the ends of two other walls lie there is no wall (the annex against the house).
  The ruin therefore stands on the lines of the walls it had.
- **Stumps.** Closed pieces with slanted tops, at least 8 % of the roof level: `corner_permille` at a corner (one height for
  both of its walls), falling to `middle_permille` over `corner_reach_mm`; `blown_permille` of the pieces between are down
  to the least height; the back wall keeps `back_permille` more.
  `tall` of a yard names the corners that stand clearly higher (the center: 85 % and 64 %), so the outline reads from far. A door is a gap and a window a notch down to its sill.
  Under the break the plaster is off and brick shows (level 0). A coarser level joins pieces, the corners stay.
- **Rubble.** `states::rubble_of` (the bed of the heavy state) with `bed`, in the material `ruin_ash` (surface `ash`: the
  pieces of `rubble`, burnt and under grey ash), charred beams from a wall into the shell, and the `skirt`: slopes of brick
  rubble along the foot of every wall, outside and inside, the rim in tongues and bays 0.3 to 1.4 m out, with loose brick
  on them and past them.
- **Yard** (`yards`, one entry per record; a Veyran structure's is `veyran_<record>`): the slab in cracked plates, some heaved and some gone, its
  corners broken off at an angle, scorch marks, and a list
  of wrecked things (beam, bar, lattice, drum, engine, planks, lumps, ash), each with the coarsest level that has it.
- **No player colour and no lamps.** Anchors `fx_fire_<n>` and `fx_smoke_<n>`, two of each, on the rubble of level 0.
- **An image of its own** (`remains.side`, 1024: `<stem>_ruin_basecolor.png`), so the other files keep their bytes.

The construction center: 3855 / 1283 / 308 triangles (budget 4000 / 1600 / 400), about 17 texels a metre.

Gaps: a
recipe without `volumes` takes the hull of its body; the rim of the rubble and the bed of the slab end without a fade on the grass.

- **Timber** (`wreck: Timber`, the barracks): the planks are gone and the stumps are the brick the wall stood on, brick
  on both faces and as thick as `wall.thick`; the wood that lies about is weathered (`arch_planks_old`), not charred, and
  the floor under it is not scorched. A charred timber ruin read as two black frames.


## The Veyran shells (WP11.14v0)

Shared pieces for the seven Veyran structures. The structures built on them are in the set one by one; the
probes themselves are in neither the set nor the game. Numbers: `veyran` of
`structures_v6.ron`. Code: `v6/structures/veyran.rs`; the two probes that show them: `veyran_probe.rs`.

- **Concrete hall** (`concrete_hall`): chamfered corners, board-form lift lines and tie holes, water stains, plinth,
  buttresses with sloped heads, hooded slit windows, a riveted gate, parapet with coping, crimson trim under it.
- **Plate shed** (`plate_shed`): riveted grey-blue plate walls with seams, streaks and louvres, saw-tooth plate roof
  with glazed faces away from the game camera, sloped gable parapets, rafters.
- **Flat plate roof** (`flat_roof`) on steel purlins, plates gone by wear.
- **Lattice gantry** (`lattice_gantry`), whole or with one tower down; `vent`, `ladder`.
- **Rule:** a broken Veyran structure is masonry rubble whatever `wreck` its record says, in the heavy state and the
  cold ruin (the masonry heap still has a few beams). Meridian keeps the record's.
- **Rule:** a Veyran cold ruin takes the yard `veyran_<record>` only; without one it has none.
- Pictures: `SF_OUT=<dir> cargo test -p sf_model_gen --test fast -- write_the_veyran_probes --ignored`, then
  `concept_views` with `SF_GLB` on the written files.

## The Veyran power plant (WP11.14v1)

- Kind 1, 2 x 3. `unit_defs.ron` names `set_v6/veyran_power_plant.glb`; `wrecks.ron` `ruins` names its cold ruin.
- Anchors: `fx_steam_<i>` over a whole tower, `fx_fire_tank_<i>` on the floor of a broken one, `fx_chimney_0`, `light_door`, `light_flood_0` and `light_flood_1` on the two ends of the transformer portal (pinned by `the_veyran_power_names_its_points`).
- Windows (11.14v8) are flat upright quads: the side slits between the buttresses, a clerestory over the gate, the side and south end of the turbine monitor. The hall front has no team band (the gate fills that face).
- Damaged breaks a tower lip and holes the hall roof; heavily damaged breaks both towers low and tears the stack.
- **Rule:** in the damaged, heavy and ruin states of a Veyran structure brick, plaster, stone, timber, char and rust of the shared pieces become concrete and plate (`states.rs::veyran_rubble`).

## The Veyran construction center (WP11.14v5)

- Kind 0, 4 x 4. `unit_defs.ron` names `set_v6/veyran_construction_center.glb`; `wrecks.ron` `ruins` names its cold ruin (last entry). There is no build card.
- A stepped concrete keep: a hall, a set-back keep and a control cab under closed roofs, seven sloped buttresses with a broad team band each, a garage with a bulldozer on the front, a yellow tower crane with a long jib, counterweight and load at the back, a red and white mast at the back left, a fenced stock yard on +x. Numbers `veyran_center` of `structures_v6.ron`.
- The apron is laid in pieces that follow the hall and the garage: a piece over a volume is cut along that volume's break, which runs below the ground outside it.
- Damaged: the hall roof is holed, the crane's load is gone. Heavily damaged: the roof is open, the jib lies down, the mast is a stump, one lamp is left.
- The slit windows of the keep (two on the front, two narrow ones on +x, all between the buttresses), the glazed band of the cab and the windows of the hall shell (-x, -z and +x) are `arch_glass` faces and listed in `assets/config/window_panes.ron`, so they light in the dusk presets (`light_look.md`, "Windows").
- Named points of the finished working building (empty nodes, pinned by `the_veyran_center_names_its_points`; model mm, y up):

| name | x, y, z |
|---|---|
| `fx_chimney_0` | -4700, 5500, -3500 |
| `fx_steam_0` | 1500, 4150, -600 |
| `light_flood_0` | -6300, 3580, 6300 |
| `light_flood_1` | 3100, 3580, 6400 |
| `light_door` | -2300, 2300, 4080 |

## The Veyran vehicle factory (WP11.14v4)

- Kind 4, 3 x 4. `unit_defs.ron` names `set_v6/veyran_vehicle_factory.glb`; `wrecks.ron` `ruins` names its cold ruin (last entry).
- One long concrete assembly hall with a closed mansard roof of plates and four leaning concrete frames, the gate on +x under a cantilevered canopy, a second wide open door in the south wall (the game camera looks from the south; `the_veyran_factory_south_door_is_not_hidden`), a low parts annex with two goose-neck exhausts behind, a yard in front with the crane to the east of the door and chassis and wheels to the west. Numbers `veyran_factory` of `structures_v6.ron` (small detail offsets are literals in the recipe).
- Vehicles leave by the exit cell at model z +2000: the lane from the gate to the +x edge holds nothing solid up to the canopy (`the_veyran_factory_lane_is_clear`).
- Named points of the finished building (empty nodes, pinned by `the_veyran_factory_names_its_points`; model mm, y up):
  `fx_chimney_0` (-2700, 6450, -4550), `fx_chimney_1` (-1600, 6450, -4550), `fx_steam_0` (1700, 5800, 600), `light_flood_0` (4900, 2980, 4800), `light_flood_1` (-4800, 2980, 7000), `light_door` (-850, 2700, 4650, the south door).
- Team: one broad band on each bay of the south slope, two strips on the canopy, one upright band each side of the south door, strips on the roof top and annex, slashes on the gate frame; apron markers only while going up or heavily damaged.
- Damaged opens one slope bay and one roof plate and breaks windows; heavily damaged opens the roof wide, drops the crane girder, breaks an exhaust and takes one floodlight.
- Windows are single flat quads in `arch_glass`. The upright ones are listed in `assets/config/window_panes.ron` and light in the dusk presets; the skylights are flat and stay dark. The heavily damaged state has no third window over the gate (the break runs through its place).

## The Veyran refinery (WP11.14v3)

- Kind 2, 3 x 4. `unit_defs.ron` names `set_v6/veyran_refinery.glb`; `wrecks.ron` `ruins` names its cold ruin (last entry).
- A concrete crusher hall with an open dock bay on +x and a ramp to the +x edge on the row z +2000 (where the sim docks), a plant block with a steel stack, two plate silos, a cased conveyor up to them, a low service wing. Numbers `veyran_refinery` of `structures_v6.ron`.
- The halls are long and low with closed plate roofs inside a low parapet (`parapet_mm`), with roof boxes and ducts. Team marks are a few large bands: one round each silo, one along the wing wall and over the dock mouth (`band_mm`), and strips along the parapets (`strip_mm`). Apron markers only while going up or heavily damaged.
- A hall going up has no crimson trim (the scaffolding cut runs through it). At the far level a standing hall is one closed block with its holes as dark patches, a hall going up a block without trim. A heavily damaged hall draws no lift lines (`broken_lift_mm`, triangle budget).
- Ore is the material `st_ore` (warm orange). Windows are single flat quads facing out in `arch_glass` (listed in `assets/config/window_panes.ron`, lit in the dusk presets).
- Named points of the finished working building (empty nodes, pinned by `the_veyran_refinery_names_its_points`; model mm, y up):
  `fx_chimney_0` (-4000, 8300, 5600), `fx_steam_0` (-1600, 5150, 4000), `light_flood_0` (5000, 2980, -400), `light_flood_1` (-4600, 2980, 7300), `light_door` (3500, 2800, 2000).
- Damaged holes the roofs, tears a hole in one silo with ore at its foot, hangs the belt and breaks windows; heavily damaged opens the roofs, tears that silo open (`fx_smoke_silo_1`), drops the conveyor and takes one floodlight.
- Triangle budget, heavily damaged: from the middle level on the plant and wing take the far level's plain shell; at the far level the dock mouth has no buttresses and one ore heap; at the near level the bay has one ore lump less.

## The Veyran barracks (WP11.14v2)

- Kind 3, 2 x 3. `unit_defs.ron` names `set_v6/veyran_barracks.glb`; `wrecks.ron` `ruins` names its cold ruin (last entry).
- A two-storey concrete dormitory with two rows of windows, a saw-tooth plate mess wing, a steel watch tower and a drill yard. Numbers `veyran_barracks` of `structures_v6.ron`.
- Anchors: `fx_chimney_0`, `light_door`, `light_flood_0` on the tower, `light_flood_1` on the yard lamp, `fx_steam_0` over a roof vent (pinned by `the_veyran_barracks_names_its_points`).
- Places (11.14v8), all in `structures_v6.ron`: `yard_lamp_mm`, `barrels_at_mm`, `crates_at_mm`, `cable_tray_z_mm`; the power plant's `clerestory_mm`, `monitor_slits_mm`, `jumpers_mm`. Pinned and range-checked by `the_veyran_detail_places_are_pinned_and_checked`.
- Windows (11.14v8): side windows stand at `side_windows_mm`, on the flat wall and clear of the buttresses; the front keeps one over the door; the tower slit lights too.
- Damaged holes both roofs and breaks windows; heavily damaged opens them wide and takes the tower cabin.
- Team colour: slanted stencil bands on the walls and the tower cabin, warning stripes on the parapet cap and one painted bay in the yard.
- The portrait (225 x 303) cuts the rear of every wide structure (`structure_wider_pct`): the tower stands far enough forward to stay whole, the back end of the dormitory is cut.
- Gap: window, tower and yard offsets are literals in the recipe, not RON.

## The Veyran radar (WP11.14v6)

- Kind 5, 2 x 2. `unit_defs.ron` names `set_v6/veyran_radar.glb`; `wrecks.ron` `ruins` names its cold ruin (last entry).
- A concrete blockhouse with eight sloped buttresses (a team band on each; two on the back, which the build card shows) under a closed flat roof, a large ribbed dish on a lattice tower on the roof, a small mesh antenna beside it, a diesel generator with a chimney on +x, a low fence and two lamps. Numbers `veyran_radar` of `structures_v6.ron`.
- Damaged: the roof is holed, the mesh antenna is gone. Heavily damaged: the roof is open, the dish stands on its rim in the front yard, the tower is cut, one lamp is left.
- Lit windows (`assets/config/window_panes.ron`): a slit on the back and one on -x, and two beside the door, all between the sloped buttresses (`slits_mm`, `windows_mm`). +x has none (the generator stands before it). Heavily damaged, the two beside the door are gone (the fallen dish lies before them).
- Nothing turns the dish (structures have no turning part).
- Named points of the finished working building (empty nodes, pinned by `the_veyran_radar_names_its_points`; model mm, y up):

| name | x, y, z |
|---|---|
| `fx_chimney_0` | 3050, 3350, -450 |
| `light_flood_0` | -3300, 2780, 3350 |
| `light_flood_1` | 3250, 2780, -3300 |
| `light_door` | -800, 1940, 1860 |

## The Veyran ore silo (WP11.14v7)

- `unit_defs.ron` names `set_v6/veyran_ore_silo.glb` (kind 43, footprint 2 x 2 cells, as the Meridian ore silo); `wrecks.ron` `ruins` names its cold ruin (last entry).
- Three riveted drums on concrete plinths joined by a pipe truss, a loading shed with a conveyor of orange ore into a trough, a pressure gauge, a lamp post. Numbers `veyran_silo` of `structures_v6.ron`.
- Heavily damaged: one drum is torn open. The cold ruin has the drum stumps and fallen plate.
- Lit windows (`assets/config/window_panes.ron`): two panes on the shed's -x wall in the finished and damaged files; the heavily damaged file has none.
- Named points of the finished working building (empty nodes, pinned by `the_veyran_silo_names_its_points`; model mm, y up):

| name | x, y, z |
|---|---|
| `light_door` | -2450, 1540, 1700 |
| `fx_steam_0` | -1800, 3286, 300 |
| `light_flood_0` | 3050, 2780, 2600 |

## The shipyards (WP11.14s1)

- Kind 8, 4 x 5 cells, `needs_water`, exit side +X. `unit_defs.ron` names `set_v6/meridian_shipyard.glb` and `set_v6/veyran_shipyard.glb`; `wrecks.ron` `ruins` names their cold ruins (last entries).
- Both are drydocks whose basin is open to +X. Meridian: sand concrete quays with a step, a gantry truss crane, floodlight masts, a workshop shed, rails, bollards, drums, crates, rope coils. Veyran: plate quays with sloped buttresses, a covered hall under a gantry portal, an armoured control tower with windows. Numbers `shipyard` and `veyran_shipyard` of `structures_v6.ron`.
- Damaged: Meridian hangs its hook askew and loses part of the shed roof; Veyran holes its hall roof. Heavily damaged: the crane jib sags into the basin; the portal beam falls and the far half of the hall roof is gone.
- Shipyard palette and far level (WP11.14s1): `st_sand` is the last entry of `ruin.materials`, so no palette index moves. The Veyran shipyard drops its posts, buttresses, lamp post meshes and the three struts under the front gable at LOD2; the Meridian one drops its floodlight masts there. The `light_flood_<i>` anchors stay at every level.

## The Veyran fortified bunker (WP11.14b1)

- Kind 10, 2 x 2 cells, garrison 5. `unit_defs.ron` names `set_v6/veyran_fortified_bunker.glb`; `wrecks.ron` `ruins` names its cold ruin (last entry).
- A low pillbox of sloped concrete and plate on a slab apron: firing slits under blast shields, a steel door with an amber lamp (`light_door`), striped cheek plates, blast teeth, sandbags, roof hatch, periscope cupola, louvres, antenna, ladder, crates and a drum. Numbers are `veyran_bunker` of `structures_v6.ron`; triangle budget (8000, 2400, 500).
- Damaged: a hole in the roof and torn blast shields. Heavily damaged: the front half of the roof and the cupola gone.

## The defence towers and the decoy (WP11.14t1)

- Kind 6 (`defence_tower`, both factions) and kind 9 (`decoy_emplacement`, Meridian), 1 x 1 cell. `unit_defs.ron` names the `set_v6` files; `wrecks.ron` `ruins` names their cold ruins (last three entries). Triangle budget (8000, 2400, 500).
- A recipe may carry a turret (`Built::mount`): the finished, damaged and heavily damaged states then have `body > [turret > [barrel > [muzzle]], fx_smoke_0, fx_fire_0]` at all three levels, the barrels resting along +x. Foundation, scaffolding and ruin have no turret.
- An octagonal bastion on a slab with buttresses, a firing slit and a ladder, a turret with twin cannons and a searchlight. Meridian: sand concrete, olive turret, sandbags. Veyran: blue-grey plate, louvres, fixed red diagonals, a wedge turret. Numbers are `defence_tower` of `structures_v6.ron`.
- The decoy is the Meridian tower with wood-coloured barrels: the same shape and node tree.
- Damaged: scars and soot. Heavily damaged: the bastion broken, the turret down in it, no searchlight, the barrels drooping.
- Team colour: a flat ring on the roof lip (`team_ring_mm` first number), and on the turret roof a ring (Meridian dome) or a band across the back (Veyran wedge), `team_ring_mm` second number. With it the finished and damaged towers and decoy no longer have the checker's top-down team finding; their foundation, scaffolding and heavily damaged states still do.
- Pictures on map `m2` by the pontoon bridge, software adapter: `docs/screenshots/wp11.14t1/`.

## The advanced defences (WP11.14t2)

- Kind 7 (`advanced_defences`, both factions), 2 x 2 cells. `unit_defs.ron` names `set_v6/meridian_advanced_defences.glb` and `set_v6/veyran_advanced_defences.glb`; `wrecks.ron` `ruins` names their cold ruins (last two entries). Triangle budget (8000, 2400, 500).
- The defence tower's shape on a 2 x 2 footprint, with a door, a bigger turret, a roof hatch and muzzle brakes. Node tree, turret rule and damaged states as for the towers. Numbers are `advanced_defences` of `structures_v6.ron`.
- With advanced defences now a set-v6 ruin, the roster test's "no own ruin" example is `fuel_depot`.
- Pictures on map `m2`, software adapter: `docs/screenshots/wp11.14t2/`.

## Windows stand clear (Veyran refinery, construction center, power plant)

The slit windows of these three concrete halls, and the refinery's flat windows, are placed after everything else of the
building is built (`veyran::seat`): a window slides along its wall, at most 1.8 m, to the nearest place where nothing
stands in front of it and the wall is still behind it; without such a place it is left out. Before, buttresses, piers
and neighbouring walls ran through lit panes. Gaps: the other buildings place their windows by their recipes and are not
checked this way; things added as team marks after the body are not looked at.
