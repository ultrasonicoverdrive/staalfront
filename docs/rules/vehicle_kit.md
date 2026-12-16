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
  (`the_heavy_tanks_keep_the_node_tree_and_anchors_of_set_v5`), their triangles 3978 / 1076 / 132 (Meridian) and
  3928 / 1016 / 154 (Veyran), after look round 2 of WP11.12j;
* the design sheets (`assets/design/sheets/*_heavy_tank.ron`, written from the concept image): six road wheels, 58 per
  cent as wide (60 since round 2: the fender lip) and 49 / 48 per cent as high as long (Meridian / Veyran; they were
  58 and 42 / 41 before WP11.12j), turret at -45 per mille, barrel 440 per mille, within 5 per cent.
* the look of WP11.12j (`tests/vehicle_kit.rs`): deck at 1550 mm and turret roofs at 1100 / 1000 mm
  (`the_hulls_are_tall_and_the_turrets_taller`), the Veyran turret of eight facets in five rings
  (`the_veyran_turret_has_eight_facets_and_the_roofs_are_this_tall`), the brown of the stowage as a seventh material
  (`the_stowage_is_brown_and_the_brown_is_in_the_palette_file`), one barrel shape per faction
  (`each_faction_has_a_barrel_of_its_own`), and the team panels and share
  (`the_team_colour_is_big_panels_on_the_turret_flanks_and_the_share_stays_in_the_rule`).

## The look of the heavy tanks (WP11.12j)

**Round 1** (taller hulls with a sloped glacis, a faceted Veyran turret, the brown of the stowage, a barrel of its own
per faction, larger team panels) and **round 2** (the owner's look gate, judged against the Meridian side-by-side):

* **Hull and running gear.** Deck at 1550 mm. The lower body is narrow (half width 1300 mm, inside the track's inner face
  at 1400 mm), so the six road wheels, the sprocket, the idler and the track stand free; above them a fender lip
  (985 to 1050 mm, out to 1990 mm) overhangs the track, and the sides go up to 1050 mm and then a sloped glacis to the deck
  (front edge 2500 mm Meridian, 2200 mm Veyran). Skirt panels cover only the upper side, 1010 to 1350 mm, four a side,
  24 mm thick with 16 mm gaps (thin panel lines, not ribs; `skirt_mm` and `skirt_gap_mm` in the RON). Test:
  `the_hulls_are_tall_the_turrets_taller_and_the_wheels_stand_free`.
* **Turret.** About 57 per cent of the hull length: the Meridian dome has six rings with chamfers that grow towards the
  roof (roof 1100 mm above the ring), the Veyran shell five rings of eight facets (roof 1000 mm). The commander's cupola
  with the machine gun, a hatch, the dish, smoke dischargers and the exhaust sit on the roof; the antennas moved to the
  turret bustle at the rear, where an ammunition crate each side and a brown tarp are stowed. The gun mount moved
  forward with the bigger turret (barrel node at x 1700; the muzzle anchors stay 2870 from it).
* **Stowage.** Big drums on the rear deck corners, a crate and brown bedrolls on the right fender, crates, tarp and
  jerrycans on the left. The brown is a seventh material on the two tanks only (`Palette::materials_with_stowage`,
  slot `STOWAGE`, painted as `paint3`).
* **Barrels, brakes.** In `tanks.<faction>` of the RON: the profile, its corners and the brake. Meridian a slim
  round tube stepping up to 150 mm; Veyran an eight-sided shroud of 195 mm stepping down to 140 mm. The file loader
  refuses a barrel whose end plus brake plus 20 mm is not 2870 (the muzzle anchors).
* **Team colour (G-C1).** Worn stripes, not slabs. Layout in the RON (`deck_stripes`, `roof_stripes`, `flank_stripes`;
  every stripe at most 1.2 m, checked on load): across the deck, across the turret roof, down both turret flanks,
  plus a thin frame round the roof. Top-down share 20 to 30 per cent in level 0 (`the_team_colour_is_...`). The painter
  wears the mask (`StemLook.team_wear`, only for the two heavy tanks): a dirty darkening where a noise passes a
  threshold and chips along hard edges where steel shows. A stem look also lets team faces on the sides become the
  mask (`team_min_ny` -1000), so the flank stripes are real team colour.
* **Base colour.** Meridian is a sand with light blotches (`looks[0].camo_base` 172, 154, 116), Veyran a light steel
  blue-grey (150, 162, 176), read off the concept art; only these two stems use them (`with_vehicle_look`), every other
  vehicle keeps the faction's look, so their files are unchanged.
* **Not in the RON.** Where a piece sits (positions of crates, drums, the antenna, the hull and turret ring tables) and
  the ring dimensions of the two turrets stay as numbers in the recipe, as in every recipe of set v5.

## Known gaps

* The sprocket's and idler's faces are paint, not metal, on purpose: the sheet test counts the flat metal discs of one
  size as road wheels, and a bigger sprocket disc would hide them.
* The tyre tread has a table row and a test but no tank uses it; the wheeled vehicles of WP11.12k do.
* Recipes keep where a piece sits as numbers in Rust (as every recipe of set v5 does); only what a piece looks like,
  its level table and the painter layers are RON data.
* The brown of the stowage is a seventh material only on the two heavy tanks; the other kit vehicles (WP11.12j-k)
  take it the same way when they need it.
* The glacis carries no team stripe (a stripe on the slope needs a plane per ring) and the hull has no cast detail on its
  front plate. The team colour in the picture is the render tool's saturated blue; how muted it is in the world is the
  shader's business, not the model's. The top-down share rests on the deck stripes, which the rear drums and the
  crates partly cover, so level 2 (no stowage) reads higher than level 0.
