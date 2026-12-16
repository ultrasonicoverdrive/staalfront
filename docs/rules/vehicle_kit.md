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
  (`the_heavy_tanks_keep_the_node_tree_and_anchors_of_set_v5`), their triangles 3908 / 970 / 110 (Meridian) and
  3786 / 950 / 132 (Veyran), after the look round of WP11.12j;
* the design sheets (`assets/design/sheets/*_heavy_tank.ron`, written from the concept image): six road wheels, 58 per
  cent as wide and 48 / 47 per cent as high as long (Meridian / Veyran; they were 42 / 41 before the taller hulls of
  WP11.12j), turret at -45 per mille, barrel 440 per mille, within 5 per cent.
* the look of WP11.12j (`tests/vehicle_kit.rs`): deck at 1550 mm and turret roofs at 950 / 880 mm
  (`the_hulls_are_tall_and_the_turrets_taller`), the Veyran turret of eight facets in five rings
  (`the_veyran_turret_has_eight_facets_and_the_roofs_are_this_tall`), the brown of the stowage as a seventh material
  (`the_stowage_is_brown_and_the_brown_is_in_the_palette_file`), one barrel shape per faction
  (`each_faction_has_a_barrel_of_its_own`), and the team panels and share
  (`the_team_colour_is_big_panels_on_the_turret_flanks_and_the_share_stays_in_the_rule`).

## The look of the heavy tanks (WP11.12j, round 1)

* **Taller hulls.** The deck is 1550 mm above the ground (was 1250), the hull sides go straight up to 1050 mm and a sloped
  glacis runs from there to the deck (front edge 2500 mm for Meridian, 2200 mm for Veyran, whose slope is steeper), the
  skirt panels stand to 1350 mm. Turret roofs: 950 mm (Meridian) and 880 mm (Veyran) above the ring.
* **Veyran turret.** Eight-sided outlines (`plates::facets`, two corners cut at the back) in five rings, roof frame to
  match, instead of the six-sided wedge.
* **Brown stowage.** `model_palette.ron` has a `stowage` colour per faction. A tank gets it as a seventh material named
  `paint3` (`Palette::materials_with_stowage`, slot `STOWAGE`); the painter treats it as a second paint, so it needs no
  painter change and every other model keeps its six slots. Bedrolls, the tarp on the left crate and a new tarp over
  the turret's rear bin use it.
* **Barrels.** Meridian: a slim round tube (radius 120) that steps up to 150 for its front half, brake radius 120.
  Veyran: an eight-sided shroud (radius 195) that steps down to 140, brake radius 140. Both brakes are 300 long, so
  the muzzle anchors stay at x 2870.
* **Team colour (G-C1).** Panels on both turret flanks (1.1 m wide on Meridian, 0.9 m on Veyran, one quad per step of
  the turret wall, `plates::turret_wall`; levels 0 and 1 only), a wider roof frame (about 0.4 m), a deck panel at the
  rear (1.0 m) and one on the front deck (1.15 m). No team surface is wider than 1.2 m in the direction it runs. Top-down
  share, measured with `stages::team_share`: see the PR for the before and after numbers; the test holds it in
  20 to 30 per cent.

## Known gaps

* The sprocket's and idler's faces are paint, not metal, on purpose: the sheet test counts the flat metal discs of one
  size as road wheels, and a bigger sprocket disc would hide them.
* The tyre tread has a table row and a test but no tank uses it; the wheeled vehicles of WP11.12k do.
* Recipes keep where a piece sits as numbers in Rust (as every recipe of set v5 does); only what a piece looks like,
  its level table and the painter layers are RON data.
* The brown of the stowage is a seventh material only on the two heavy tanks; the other kit vehicles (WP11.12j-k)
  take it the same way when they need it.
* Round 1 of the look gate: the turrets are still smaller against the hull than in the concept, the glacis carries no
  team stripe (a stripe on the slope needs a plane per ring), the hull has no cast detail on its front plate, and the
  barrel profiles, the panel positions and the deck heights stay as numbers in the recipe (as every recipe of set v5
  does), not in RON.
