# The vehicle kit of set v6 (WP11.12h)

Not a game rule: how a vehicle of set v6 is built and painted, and what is pinned. Nothing here reaches `sf_sim`; the
simulation does not read the model. See `docs/pipeline/likeness.md` for the harness and `docs/pipeline/rust_painter.md`
for the painter.

## The pieces

`tools/sf_model_gen/src/v6/kit/` holds the pieces a vehicle recipe is made of, in three families:

* `running_gear.rs`: road wheel (tyre, flat metal face, hub boss), sprocket (dished disc with 16 teeth), idler,
  return roller, the track run (a convex band round sprocket and idler, its top run lowered by the sag) with shoes on
  the end arcs and on the top run outside the skirt (every second link, the middle of the top run dipping by the
  sag), tyre tread ribs for wheeled vehicles.
* `plates.rs`: armour plate with bevels, cut plate (corners cut), sloped plate (an appliqué wedge), skirt panel, cast
  turret shell (rounded for Meridian, faceted for Veyran) and its mantlet, muzzle brake, headlight, engine grille.
* `stowage.rs`: crate (lid cross), jerrycan, drum, bedroll with straps, tarp with a fold, spare track links, shovel,
  pintle machine gun, whip antenna, dish, smoke dischargers, exhaust with an elbow, commander's cupola with vision
  blocks.

The recipe (`v6/heavy_tank.rs`) says where a piece sits on a hull; what a piece looks like is in
`assets/design/model_paint_vehicle.ron`. A **piece** is a function of the config and a `Lod`; in a level above its
`last_level` it returns an empty mesh.

## The level table

`pieces` in the RON file: per piece the last level it is built in (0 = only the full model) and the corner count of its
round parts at level 0 (halved per level, at least 4). Pinned twice: the file's rows by
`the_level_table_lists_these_pieces`, and the triangles of every piece at level 0, 1 and 2, built once with its
reference parameters, by `every_piece_has_this_many_triangles_per_level` (a table of 29 rows; the sum of one of each is
1,652 / 398 / 34 against the budget 4000 / 1200 / 300).

A plain box is 12 triangles (`plain_box`), whatever its size: the kit's `closed_box` bevels a box of 240 mm or more at
level 0 and costs four times as many.

## Painter layers (not geometry)

Rivets, weld beads and track links are laid on by the painter, only for the kit's vehicles (`Config::with_vehicle`;
`model_paint.ron` has none, so every other model paints as before):

* **rivets**: a row `inset_mm` from every hard edge longer than `min_edge_mm`, one every `spacing_mm`, a light centre in a
  dark ring, none within one spacing of the edge's ends, none on metal or rubber;
* **weld**: a bead `width_mm` wide on such an edge with a ripple every `pitch_mm`;
* **links**: on rubber triangles of the band's tone (`links.tone`, the kit gives the band that tone, the tyres another)
  dark gaps every `pitch_mm` along X and a lighter pin in the middle of the pitch, not on faces that turn along X.

`paint::layers::vehicle_marks` is the one function; `tests/vehicle_kit.rs` calls it.

## What is pinned

* every number of the RON file, as literals (`the_shipped_file_holds_these_numbers`); a bad file is refused with the field
  named (`a_bad_config_is_refused_with_the_field_named`);
* the heavy tanks' node tree (`hull`, `turret`, `barrel`, `muzzle_l`, `muzzle_r`) and the muzzle anchors at x 2870
  (`the_heavy_tanks_keep_the_node_tree_and_anchors_of_set_v5`), their triangles 3940 / 950 / 110 (Meridian) and
  3886 / 886 / 120 (Veyran);
* the design sheets (`assets/design/sheets/*_heavy_tank.ron`, written from the concept image): six road wheels, 58 per
  cent as wide and 42 / 41 per cent as high as long, turret at -45 per mille, barrel 440 per mille, within 5 per cent.

## Known gaps

* The sprocket's and idler's faces are paint, not metal, on purpose: the sheet test counts the flat metal discs of one
  size as road wheels, and a bigger sprocket disc would hide them.
* The tyre tread has a table row and a test but no tank uses it; the wheeled vehicles of WP11.12k do.
* Recipes keep where a piece sits as numbers in Rust (as every recipe of set v5 does); only what a piece looks like,
  its level table and the painter layers are RON data.
* Stowage colours are the palette's (olive and khaki): the brown of the concept's bedrolls needs a palette slot.
