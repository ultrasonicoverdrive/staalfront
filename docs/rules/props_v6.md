# Map props of art set v6 (WP11.12o)

Presentation only; nothing here reaches `sf_sim`. Round 2 paints every model with a texture (below). The 13 prop kinds of `prop_defs.ron` get realistic models in the
Company of Heroes style with a light Command & Conquer flavour, one standing model per kind, a damaged and a heavily
damaged one and a fallen one for every destructible kind: **40 files** `assets/set_v6/neutral_prop_*.glb`.

```
cargo run -p sf_model_gen -- --set v6 --only props [--check]
```

## What is built

* **Kinds (13).** sapling, pine, broadleaf (the oak of the concept), hedge, fence, sandbag_wall, stone_wall, house_small,
  house_large, rock_small, rock_large, cliff, tank_trap. The pine has its own model (v5 used the broadleaf for all trees).
* **Stages.** Standing: `neutral_prop_<id>.glb`; damaged: `_damaged`; heavily damaged: `_heavily_damaged` (the suffixes of
  `damage.ron`, found by `roster.rs` when the file exists); the destructible kinds (sapling, pine, broadleaf, hedge,
  fence, sandbag_wall, stone_wall, house_small, house_large) also have `_fallen`, named by the `fallen` look of
  `prop_looks.ron`. Damaged trees lose foliage, a heavily damaged pine is snapped, houses lose roof tiles and wall
  pieces, stone walls get holes, sandbag walls lose bags.
* **Fallen.** A fallen tree has its foot (the root plate or the stump) at the origin and lies along +x: the fall
  animation of WP11.14j tips the standing model about its foot, the book turns the fallen one by the fall direction.
  Fallen walls and hedges are rubble, houses a heap of rubble with beams.
* **Size.** The models are made in true metres (1 cell = 4000 mm) and `prop_looks.ron` says `natural_size: true` for all of
  them: `roster.rs` (`prop_fit`) then gives them no footprint to be fitted to. Without it a sapling (footprint 1x1) would be
  stretched to the width of an oak and the fallen tree shrunk to one cell. Walls, hedges, fences and sandbags span
  x = -2000..2000 so a row of them meets at the cell edge. Set v5 models keep the old fitting (the field is optional).
* **Model rules.** Front +x, up +y, origin at the footprint centre on the ground, three levels of detail (`_LOD0..2`),
  one `body` node, one base-colour texture shared by the three levels (see "Paint"). The checker's decor
  role list got `prop` (`tools/sf_asset_check/src/class.rs`), so a prop has the decor triangle budget 1500 / 500 / 150
  and the other findings of decor.
* **Triangles.** Per kind and level in `props_v6.ron` (`budgets`), measured numbers pinned by `props_v6.rs` (`BOXES`):
  the oak is 1456 / 414 / 102, the pine 1309 / 318 / 138, the hedge 1164 / 423 / 50, the stone wall 746 / 390 / 24, the
  fence 162 / 114 / 48. The levels are the pack's (`models.ron`: `set_v6` has `lod_px: [60, 30]`).
* **The two loose boulders** (`rock_small`, `rock_large`) are new models since WP11.20d-2, made and painted by the generator of
  the outcrops (`outcrop_v6.ron`), so a loose stone is of the same rock as the outcrop beside it. They cost more: level 0 went
  from 167 to 366 and from 270 to 454 triangles (budgets 250 to 400 and 400 to 480), the files from 104 to 311 kB and from 378 to
  1240 kB. The small one is smaller on the ground than before: 2.08 x 1.70 m, it was 2.94 x 2.50 m.

## Paint (round 2)

The models are painted, not vertex-coloured: `tools/sf_model_gen/src/v6/props/paint.rs` reuses the charts, packing,
rasteriser, BVH and GLB writer of the vehicle painter (`src/paint/`, WP11.12a) and has its own layers, all numbers in
`assets/design/props_paint_v6.ron`: grooves stretched along the trunk and lichen on the bark; leaf and needle noise
(a clump is one surface with `base` colour, so it is not a patchwork of triangles; light on the upper faces, dark
underneath, bright specks); stone tone per patch, hairline cracks, grain and moss on the top and low down; wood rings
stretched along the board and weathered grey; hessian weave, folds and seams and dirt at the foot on sandbags; earth with
pebbles; grass with bare patches; plaster with streaks; roof tiles and brick with joints; rust. Ambient occlusion by nine
rays per texel. The grain direction is the longest edge of the triangle, so a board, a post and a trunk get their grain
along their length without a per-kind table.
* **Soft normals.** Foliage clumps are marked lathed, and the writer smooths lathed triangles whose normals are within
  `crease_cos_permille` (250, 75 degrees) of each other (`shade::corner_normals_crease`), so a clump lights as one rounded
  mass. Rocks keep their facets.
* **Leaf cards (round 3).** Since the merge of #238 (WP11.11g) the renderer has cutout materials; the trees and hedges
  are now leaf cards, see "Leaf cards" below. The other props stay opaque.
* **Size.** Images are 512 x 512 (1024 for the oak, the pine and the large house, 256 for the small rock and the tank
  trap); the 40 files are about 21 MB together (`the_committed_files_are_what_a_fresh_run_writes_and_are_pinned` caps the
  total at 25 MB).
* **Tests.** `props_v6.rs`: `the_paint_numbers_are_pinned`, `a_broken_paint_file_is_refused`, `every_material_has_a_surface`,
  `every_model_is_painted_with_one_texture` (TEXCOORD_0, one PNG, no COLOR_0), `a_material_changes_the_colour_of_its_texels`,
  `two_runs_write_the_same_bytes`.

## Leaf cards (round 3)

The crowns of the oak and the sapling, the tiers of the pine and the hedge are **cutout leaf cards** (alpha-tested quads,
drawn two-sided by the cutout pipeline of WP11.11g; conventions in `docs/rules/foliage_look.md`). Geometry in
`tools/sf_model_gen/src/v6/props/cards.rs` and `plants.rs`, pictures in `leafpaint.rs`, numbers in `props_v6.ron`
(`<tree>.cards`, `card_len`, `card_wide`, `card_rise`, `core`, `core_min_r`, `pine.branch_*`, `tree.dry_share`,
`tree.card_floor`; level 1 and 2: `<tree>.level_cards`, `<tree>.full`, `pine.full`, `tree.level_*`, `tree.full_jitter`) and in the `cards` part of `props_paint_v6.ron`.

* **Cards, level 0.** A crown clump is a spray of `<tree>.cards` crossed cards (oak 6, sapling 4, hedge 5) turned about a
  branch that grows from the trunk's axis out to the clump and `card_rise` up, plus a dark core lump in clumps of at
  least `core_min_r` so the crown is not see-through. A pine tier is `pine.branches` (7) drooping branch cards round a
  dark core cone, each crossed by an upright card. A card is two triangles of a card
  material (`card_leaf`, `card_dry`, `card_needle`); which corner is which rides in the triangle's tone (`CARD_TONE` +
  variant x 2 + half; a painted model never shades by tone). Damaged trees turn `tree.dry_share` (0 / 350 / 650 per mille)
  of their cards dry; a fallen hedge uses the stage-1 share. No card reaches under the ground (`tree.card_floor`).
* **Cards, level 1 and 2 (WP11.20w-1).** Every clump and tier that level 0 has keeps cards, so the outline stays; there
  are fewer of them, with fuller pictures, so that a level covers what the finer one covers and is cheap to draw.
  - Standing broadleaf and sapling: nearly level cards (`<tree>.level_cards`: height, half length, half width, least
    distance from the axis), one above and one below the middle of a clump at level 1; the lower one is left out near the
    axis, where nobody sees it. A card leans at most 10 degrees (`tree.level_lean`), so in the middle of the
    picture, where the camera looks down at 45 to 80 degrees, none is seen at less than 35 (an edge-on card is a green
    streak); the rays at the top edge are 22.5 degrees flatter, so there it can be 12.5 close up.
  - Pine: the tiers of `pine.full` with one flat card per branch, round one plain cone.
  - Hedge and the fallen plants: a spray of two cards (`<tree>.full`). Their clumps lie close together or on the ground,
    and level cards made a flat lid of them.
* **Limbs.** The oak's trunk runs up into the crown and five limbs (`oak.limbs`) run from it into the big clumps, three
  clumps close the crown over the middle; so no level shows a stump with loose clumps round it. A heavily damaged tree
  is broken off at `break_y`.
* **Order.** In every level the triangles that are no card come first, then the cards from the highest to the lowest
  (`cards::top_down`): the camera looks from above, so a leaf behind another is dropped before it is lit.
* **Atlas.** The top `side / cells` rows of the image hold `cells` (4) square pictures; the charts of trunk, boughs,
  cores and ground are packed below them (`Atlas::build_below`, `top`). The kinds a model has share the cells (one kind:
  4 variants; two kinds: 2 each). A picture keeps `pad` (4) texels transparent round its edge and the card corners sit
  `inset` (3) texels in, so no filter tap reaches the next picture; transparent texels carry the leaves' mean colour,
  spread from the leaves, so mips do not darken the edges.
  Below that row lies a second one of eight cells half as large: the full pictures of level 1 and 2 (`cards.full`), leaves
  or needles by the kind of the model. The first four are for cards above the middle of a clump, the last four for the
  underside. A level has no dry cards: the dry leaves of a damaged plant are in the picture, as many as level 0 has.
* **The light on the leaves** (`cards.full.looks`, per stem, every level): `shade` per level, `inner`, `low` and `under`, so
  that the mean colour is that of the finer level and the crown is darker inside and below. The normal of a card corner is
  that of the crown: upright, plus `out` away from its middle per axis, plus a little `clump` and `flat` (the card's own
  normal), so that a crown lights as one leafy mass and not as a heap of lumps.
* `ragged`: bays in the outline of the full leaf pictures. The dark inside of level 1 and 2 gets no baked occlusion.
* **Pictures.** A leaf cluster: a twig from the left edge (the card's root, `u` = 0) with side twigs, `count` lobed leaves
  in an ellipse round its end, rear leaves darker; a dry cluster the same in brown. A needle spray: a drooping twig with
  side twigs and needles on both sides, darker under the twig. All integer maths.
* **GLB.** A foliage model has one material `alphaMode: "MASK"`, `alphaCutoff` 0.45 (`cutoff` 450), and `COLOR_0` (VEC4):
  rgb the baked shade of a card corner (`inner` 640 per mille at the crown's centre, darker to `low` 720 under it, 1 on
  everything else), alpha the **sway weight**: a card from `card_root` at its root to `card_tip` at its tip, any other
  triangle `wood_max` times a ramp away from the tree's axis times a ramp up (so the trunk foot, the roots and the
  ground are 0; boughs and cores in the crown partial). Rows per stem in `cards.sway` (oak 650..1000, wood 350; pine
  500..1000; hedge 400..800; fallen crowns 0.15..0.45 and rigid wood). Trunk and leaves are one part, one texture: the
  trunk texels are opaque.
* **Fallen and broken.** The fallen oak, sapling and pine keep their leaf (needle) cards on the lying crown. The oak's
  root plate is a thin earthen disc (`plate_t` 170, `plate_jitter` 60, soil with a grassy rim) with thin root strands
  (radius 40) running over its face, past the rim and hanging down. The snapped pine's break, the splinters and the
  lying top's end are a new pale wood (`wood_pale`).
* **Checker.** `sf_asset_check` no longer reads the alpha of a cutout part's texture as a team mask (`team_mask`, it is
  coverage); without that all 16 foliage files failed `team` ("a neutral object has a team mask").
* **Triangles** (level 0 / 1 / 2): oak 1374 / 277 / 139, pine 1089 / 216 / 120, sapling 318 / 110 / 48, hedge
  750 / 359 / 58; all in budget (`BOXES`). The 40 files stay under the cap of 25 MB.
* **Tests** (`tests/props_v6.rs`): `the_engine_loads_trees_and_hedges_as_cutout_foliage_with_sway` (the engine's own
  loader: one cutout part per level, cutoff 0.45 on every vertex, lowest weight 0 and highest the stem's `card_tip`,
  nothing below 0.3 m sways; the other props have no cutout part), `the_cards_stay_inside_their_cells`,
  `the_card_pictures_have_holes_and_leaf_coloured_transparent_texels` (20 to 80 % covered, border transparent, hidden
  colour within 24 of the leaves), `the_card_numbers_are_pinned`, `a_broken_card_file_is_refused`,
  `every_model_is_painted_with_one_texture` (MASK and `COLOR_0` exactly on the 16 tree and hedge files). For level 1 and 2:
  `the_full_card_pictures_are_well_filled` (55 to 80 % for the leaf picture at 128 texels, 400 leaves; **known gap**: the leaf picture at 64 texels reaches 505 per mille and the needle picture 430, so their floors are 500 and 420, measured, not 550),
  `a_coarser_level_covers_and_colours_like_the_finer_one_and_is_cheap` (a processor rasteriser on the committed files:
  level 1 covers at least 0.93 of level 0 and level 2 at least 0.85 of level 1, at pitch 45 and 80 and from the sun;
  cards at most 3.0 times over a covered pixel; mean colour within 3 dE),
  `the_triangles_of_a_plant_go_from_the_core_to_the_cards_from_top_to_bottom`, `no_card_of_a_free_crown_is_seen_edge_on`.

## Numbers in data

Every number (colours, sizes, tables of clumps, tiers, stones, bags, roof tiles, openings) is in `assets/design/props_v6.ron`,
parsed and checked by `tools/sf_model_gen/src/v6/props/config.rs` (`Config::parse` refuses duplicate materials, budgets that
do not fall per level, rings under 2, tables with rows of different length). The generator reads a number by name and
records which names it read: `every_number_of_the_ron_file_is_read_by_the_generator` fails when a name is not used.
Only engine constants stay in code: the hash that jitters a lump (`geo.rs`) and the shading constants of `shade.rs`.

## Tests (what pins what)

* `tools/sf_model_gen/tests/props_v6.rs`: committed files equal a fresh run (length and FNV-1a 64 of all 40 files, `PINS`),
  box and triangles of every model at level 0 and the triangle counts of all levels (`BOXES`), budgets, material and
  table shapes as literals, refused RON edits, the checker finds nothing in any file, the pack and the looks name the
  files, damage stages take geometry away, the shape facts the game relies on (rows meet at x = +-2000, fallen is lower).
* `crates/sf_game/src/prop_looks.rs`: `the_shipped_prop_looks_are_valid_and_pinned` (model path, height, colour,
  `natural_size` of all 13 kinds and their fallen looks, as literals) and `a_broken_prop_looks_file_is_refused`.
* `crates/sf_game/src/roster.rs`: `a_natural_size_prop_model_is_not_fitted_to_the_footprint`.
* `crates/sf_game/tests/props_view.rs`: a prop takes the stage model of its hit points (all three stages have models now).
* `tools/sf_asset_check`: the `prop` role is decor.

## Not done

* The texture is procedural, at 12 to 20 mm per texel on the big trees. The crowns are leaf cards now but still darker
  and airier than the painted concept; the leaf pictures are simple lobed ovals, the four variants of a kind look much
  alike, and at level 0 a card seen edge-on shows as a line. The clumps of the broadleaf read as separate balls when
  enlarged.
* The fallen oak's root plate is a thin disc with strands, not the tangled root mass of the concept; the snapped pine's
  break is a ring of pale torn boards.
* The wind was not seen moving in the game here (the screenshots are still frames).
* No separate damaged model for rocks, the cliff and the tank trap (they cannot be destroyed).
* The concept sheet is a reference only and never enters the repo; the side-by-sides are made outside it.
