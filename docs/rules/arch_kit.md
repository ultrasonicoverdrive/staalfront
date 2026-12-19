# The architecture and prop kit of set v6 (WP11.12i)

Not a game rule: how the pieces of the rebuilt structures (WP11.12l) and decor are built and painted, and what is pinned.
Nothing here reaches `sf_sim`. Sibling of `vehicle_kit.md`. The shipped files of set v6 do not change in this package (the 40
props of WP11.12o are byte for byte as before: `props_v6.rs` passes unchanged); the kit is the stock the next packages build
from.

## The pieces

`tools/sf_model_gen/src/v6/kit/architecture.rs` and `props.rs`. A piece is a function of the `ArchConfig` (numbers of
`assets/design/model_paint_arch.ron`) and a `Lod`; frame: x along the length, y up, a front towards +z, standing on y = 0.
Triangles at level 0 / 1 / 2 with the reference size (pinned as literals by `TABLE` in `tests/arch_kit.rs`, caps in the
file's `pieces`; the budget is the checker's: decor 1500 / 500 / 150, building 8000 / 2400 / 500):

| piece | what | tris |
|---|---|---|
| `roof_tile` | gable roof, 9 slab rows a side lapping 22 mm, ridge cap, gable ends, holes (underlay + rafter) | 374 / 62 / 36 |
| `roof_corrugated` | two courses of 900 mm zigzag sheets a side, holes take a sheet | 438 / 102 / 36 |
| `chimney` | brick stack, two corbel courses, cap, two pots | 84 / 48 / 12 |
| `dormer` | front wall with window, cheeks, little tile roof, gable | 181 / 121 / 60 |
| `window` | frame, sill, glass, two bars, open shutters with battens | 156 / 48 / 12 |
| `door` | frame, plank leaf set back, ledges, step | 84 / 36 / 12 |
| `wall` | blocks round any number of openings (two storeys allowed), a window, door or barn doors in each | 960 / 420 / 12 |
| `barn_doors` | two sliding leaves with ledges and brace, posts, header, rail, dark panel | 156 / 72 / 36 |
| `timber_frame` | plaster infill, plates, posts, mid rail, a brace in every bay | 156 / 96 / 12 |
| `sandbag_run` | level 0 a lumpy bag each, levels 1 and 2 one lumpy strip a course | 336 / 36 / 24 |
| `camo_net` | opaque two-faced hessian sheet with sag and scalloped hem on four poles | 264 / 96 / 64 |
| `tent`, `tarp` | ridge tent (sagging canvas, gables, flap, poles, guy ropes); lean-to awning on four poles | 95 / 10 / 8; 188 / 80 / 64 |
| `wire_posts` | posts and three sagging strands | 396 / 102 / 75 |
| `crate_pile`, `pallet_stack`, `barrel_pile` | four crates; three pallets; four drums and one lying | 240 / 48 / 36; 396 / 72 / 36; 780 / 140 / 60 |
| `floodlight_pole`, `lattice_mast`, `telegraph_pole` | pole with two lamps; four legs, rings and diagonals; pole with arms and insulators | 120 / 48 / 24; 525 / 300 / 48; 186 / 36 / 36 |
| `test_house` | farmhouse out of the pieces above (`arch_demo::test_house`) | 5394 / 1790 / 364 (building budget) |

The far levels drop what is a few pixels: LOD2 of a wall is one block, the test house leaves crates, pallets, drums and wire
out of LOD2. Boxes are the 12-triangle plain boxes of the props (`props::geo::block`); lumps, tubes, the roof slab
(`built::prism`) are the props' own, not copied. The shipped sandbag wall of WP11.12o is not rebuilt from `sandbag_run`: its
40 files are pinned and it is a wall of exactly 4000 mm with its own tables.

## Painter layers

Brick, plaster, planks, roof tile, corrugated rust, canvas, hessian (and `sacking`: hessian without the camouflage blotches,
for sandbags) in `v6/kit/arch_paint.rs`, numbers in `model_paint_arch.ron` (`layers`). The props painter (`props/paint.rs`)
looks a material up in `props_paint_v6.ron` first, then in the kit's `materials` (name, colour, layer), so no existing model
paints differently. Every layer works in the **surface frame** of a face (`frame`: `u` along the face horizontally, `s` up its
steepest line), so courses, tile rows and ribs follow any slope and any turn of a piece. Brick: running bond, bevelled
edges, burnt bricks, soot and damp at the foot. Plaster: stains, cracks, brick showing where it has fallen (ragged dark
edge), damp, streaks. Planks: boards with gaps, grain along the board, knots, grey weathering. Roof tile: rows with a dark
lap, joints, per-tile tone, moss. Corrugated: ribs, sheet overlaps, rust patches and streaks down the slope, bolt heads.
Canvas: weave, sewn seams, sun fade, mud at the foot. Hessian: weave with dark gaps, two camouflage blotch colours, fray.

## Numbers in data (PLAN section 5 rule 6)

Everything that tunes the look is in `model_paint_arch.ron`: materials, layer numbers, the triangle table and the reference
size of every piece. `ArchConfig::parse` refuses a number outside its range (the allowed ranges are in code: `DIMS`,
`Layers::check`), a missing or unknown name, a layer name that is none of ours, a piece over its budget or rising per level.
Where a piece sits in the test house (and the demo sheets' layout) stays recipe in `arch_demo.rs`, like the recipes of the
vehicle kit. The cutout convention of WP11.11g (alphaMode MASK, sway weights) is **not used**: the net and the canvas are
opaque, the wire is a thin tube; see gaps.

## Demo

`cargo run -p sf_model_gen -- --kit-demo <dir>` paints three sheets of pieces (`kit_sheet_roofs`, `_walls`, `_props`,
`_poles`) and `kit_test_house` into GLBs (not committed, not part of any set, 1024 px textures). Rendered with the
`concept_views` tool; the test house beside the farmhouse concept with `side_by_side.ps1` (outside the repo). Pictures of the
renders (no concept image) are in `docs/screenshots/11.12i/`.

## What is pinned (`tests/arch_kit.rs`)

* every number of the file as literals (`the_shipped_file_holds_these_materials / _layer_numbers / _dimensions`); a bad file is
  refused with the field named (`a_bad_file_is_refused_with_the_field_named`); every dimension is read by a piece
  (`every_dimension_of_the_file_is_used_by_a_piece`);
* triangles of every piece per level against the budget and the caps (`every_piece_has_this_many_triangles_per_level_and_fits_its_budget`);
* shape facts: a hole removes the tiles and shows underlay and rafter (`a_hole_takes_the_tiles_out_of_a_roof_...`), a wall is open
  where its window is and shutters add leaves, overlapping openings are refused, bags at level 0 and a strip at far levels, the
  net is opaque and sags `net.sag` in the middle, the wire sags between posts, pieces stand on y = 0;
* the painter: `frame` follows a slope and a turn, every layer shows its pattern through `arch_paint::surface` (the painter's own
  function), the demo models paint to the same bytes twice.
* Mutations checked (each fails the named test, then reverted): roof holes not cut -> `a_hole_takes_...`; `frame` sign flipped ->
  `the_surface_frame_follows_...` and `every_layer_paints_...`; net sag removed -> `the_camo_net_is_opaque_and_sags_...`; shutters
  never built -> `a_wall_is_open_where_its_window_is_...`; tile lap removed -> `every_layer_paints_...`; bags built at far levels ->
  `bags_at_level_0_...`; a dimension changed in the RON -> `the_shipped_file_holds_these_dimensions`.

## Known gaps

* No cutout (MASK, sway) piece: the net edges are a scalloped hem in geometry, the wire a 3-sided tube, no barbs.
* Walls have no damage states (WP11.12l derives them); roof holes are the only damage in the kit. No ruin or scaffolding piece.
* The painter has no shingle or tile relief; tile rows are geometry (slabs) plus paint. Sandbags in the test house are a single
  short run.
* The assembled house is a demonstration, not the farmhouse of 11.12l: no balcony, no boarded windows, no lean-to roof.
* The corrugated rust is strong; tune `corrugated.rust_*` in the file when 11.12l looks at the barn.
* The demo renders are at the concept camera and two game zooms of `views.ron`; the game was not run with these pieces.
