# Terrain types and occupancy

Work package WP2.1 (PLAN.md phase 2); WP4.1 moved the movement half of the types out
(`movement.md`). Rules in our own words.

## The grid

The playfield is a grid of **gameplay cells of 4 m** (decision B12), 64 x 64 up to
256 x 256 cells. The visual terrain keeps its 1 m resolution (four samples per cell
side); the game rules in this page are per cell. A sim position is in cells
(`Fx::ONE` is one cell), so the cell of a position is its floor
(`World::cell_at`). The middle of cell `(x, y)` is `(x + 1/2, y + 1/2)`.

## Terrain types

A terrain type is data: `assets/config/terrain_types.ron` lists each type with an
`id` (the number a map file stores, never renumbered once a map uses it), a unique
`name` and two flags of its own. Adding a type is a data change; nothing in Rust names a type except
the map generator, which looks the six below up by name. **Who can cross a type, and how fast,
is not a flag of the type**: it is the cost table of the movement classes, with one entry per
class for every type here (`docs/rules/movement.md`; since WP4.1 it replaced the three
`passable` flags this file used to have).

| id | name | buildable | harvestable | Meaning |
|---|---|---|---|---|
| 0 | grass | **yes** | no | Open ground; the only terrain a structure may stand on. |
| 1 | road | no | no | Open ground that is kept free of buildings so that it stays a road. Quicker to cross than grass for the ground classes. |
| 2 | water | no | no | River and lake: foot, wheeled and tracked units cannot cross it; hover craft and vessels can. |
| 3 | rock | no | no | Steep or high ground: nothing on the ground or the water crosses it, only aircraft. |
| 4 | ore | no | **yes** | Open ground with resources on it; kept free of buildings so that harvesters can reach it. Slower to cross than grass. |
| 5 | bridge | no | no | A road over water: land crosses it, vessels pass under it, not buildable (`movement.md`, "The bridge"). |

What the flags mean, and who reads them:

* `buildable`: whether a structure may stand on the cell. Read by `Command::Place`
  (below) and `Command::PlaceStructure`; WP6.2 building placement
  (`Command::BuildStructure`, `docs/rules/buildings.md`) reads it too.
* `harvestable`: whether harvesters can take resources from the cell. Since WP7.1 the
  cells with this flag are the **field cells** of the ore state, which holds an amount per
  cell (`economy.md`); an emptied cell keeps its type.

Which cells a unit may enter and its speed there: `World::cost(class, cell)` and
`World::passable(class, cell)` (`movement.md`). The sim's `TerrainFlags` also has a derived
`ground` summary (all three ground classes can enter the type), computed from the costs and
not written by hand; it is in the terrain digest in the bits the old passable flags had, so
the checksum of every map that existed before WP4.1 is unchanged.

The values are our placeholders, not taken from any other game.

## A map's terrain layer

A map directory may hold `terrain.png`, named by `terrain_map` in `map.ron`: an 8-bit
grayscale PNG with **one pixel per gameplay cell** whose value is the type id. (A
PNG, not run-length RON: the other two layers are PNGs, the decoder and the checks
are shared, it is a few kilobytes, and an image editor can paint it; see
`sf_data::map`.) The loader refuses a layer of the wrong size, an id the table does not
define, and a file name that could leave the map directory (the same rules as the
height and material files). A map without the line has no layer and loads as before.

A world made on a map without a layer has **open ground** everywhere: every cell is
type 0, buildable, not harvestable, and every movement class moves on it at normal speed.

## Generated maps

`sf_data::map::generate` gives every map a layer (integer arithmetic only, so it is
bit-exact on every platform; pinned by `crates/sf_data/tests/golden.rs`):

1. **water** where the river is drawn (the riverbed material `sand`), **rock** where
   the rock material is (steep or high ground); a cell takes the material that
   covers at least half of its 16 samples, water first; everything else is grass;
2. **ore**: one field per 8,192 cells, at least two, each a disc of 2 to 4 cells
   radius around a grass cell, painted on grass only;
3. **road**: one cell wide, a staircase from the west edge (at a fifth of the map
   height) to the east edge (four fifths), so it always crosses the river; every
   road cell that lies on water is a **bridge**. A map under 5 cells high has no road.

## How it is drawn

Work package WP2.2. The presentation shows the terrain type of every cell, so what you
see is what units can do: the water is where vessels go, the rock is where nothing
passes, the road is where units are fast, the ore is where harvesters work, and the
bridge is a deck over the river. This is presentation only; `sf_sim` and its checksums
are not involved.

* **A map with a terrain layer** is drawn from it. The material map of the map file
  (one material per 1 m sample) is then **not used**: the terrain type decides. A map
  without a layer is drawn from its material map as before (WP1.7).
* **The mapping is data**: `assets/config/terrain_look.ron`, one entry per terrain
  type, matched by the type's **name** (ids are what map files store, names are what the
  tools use). An entry has a base colour (sRGB), a `contrast`, a procedural `pattern`
  (`Noise`, `Cracks`, `Ripples`, `Planks(count)`, `Flecks(color)`) and two style flags:
  `flat` (drawn level, no hill shading) and `liquid` (gets a shore line). A type
  without an entry is still drawn, in a colour derived from its name, so adding a type
  to `terrain_types.ron` never breaks the picture; the test
  `every_shipped_type_has_a_look_and_every_look_a_type` fails until somebody has chosen
  its colours. There are no third-party textures: every look is a 128 x 128 tileable
  texture generated in code (one repeat per 4 m, so it is aligned to the cells).
* **The colours are invented** (WP11.6e, 21-11-2026: the muted look of style G, `docs/art-style.md`
  section 11) to read from 45 to 80 degrees and to stay apart from the unit colours of the
  factions (sand, olive, weathered blue; slate, charcoal, muted crimson, `content/world.md`):
  dark olive grass, a packed-dry-earth road, a dark grey-teal water, warm light grey rock, a
  copper-brown ore with muted copper flecks and a dark red-brown timber bridge with planks.
  The old look (fresh yellow-green grass, light tan road, saturated blue water, dark gold ore,
  light wooden bridge) is gone; the colours are in `terrain_look.ron` and pinned by
  `the_shipped_terrain_colours_are_pinned`.

| type | look | style |
|---|---|---|
| grass | dark olive patches, low contrast | |
| road | packed dry earth: tan, low contrast; with the splat tiles packed earth with wheel bands, see "Road and rock" | |
| water | dark grey-teal with thin light wave crests: the bed; the moving water over it is murky brown-green ([`water_look.md`](water_look.md)) | flat, liquid |
| rock | warm light grey with dark cracks; with the splat tiles slabs and rubble, see "Road and rock" | |
| ore | dark copper-brown with muted copper flecks; with the splat tiles orange stone, see "Ore ground" | |
| bridge | dark red-brown timber, 8 planks per 4 m with dark gaps; with the splat tiles old grey-brown planks, see "The deck of a bridge" | flat |

Since WP7.1 an ore cell is drawn by how much ore it holds (four fill levels of the look, `terrain_look.ron` `resource`; `economy.md`): the table above is the full cell.

* **The minimap colours.** Until WP11.17m-3 the map of the HUD drew every cell in one flat colour of its type; since then it is a radar map with
  its own colours (`radar_look.ron`, `hud.md`, "The map") and **does not read the colours below**. They stay as the one flat colour that stands for a
  type, which the tests of the ground's look and of its readability measure against. They are taken from the
  same look: `minimap: (r, g, b)` if the entry names one, otherwise its base `color`. The
  look is the one source of a type's colour; the gameplay table `terrain_types.ron` has
  none. Only ore names a minimap colour, (141, 82, 36) since WP11.11j4a: the mean of the orange ground the game
  draws (it was (130, 76, 44), near the mean of the painted look). Tests in
  `sf_render::terrain_look` hold that every minimap colour lies within 40 (RGB distance)
  of the mean of its look's texture, that every pair is at least 50 apart, and that each
  says what its type is. **Restated in WP11.6e**, because muted colours cannot keep the old
  margins. Each new rule is followed by the old one. Grass is olive green: green level with red,
  blue 40 under. It was green 30 over both. Water is a blue-green: blue 25 over red and level with
  the green. It was blue 60 over red and 30 over green. Rock is a mid grey of low saturation
  (unchanged). Ore is warm and darker than the road (unchanged). The road is a warm tan lighter
  than the rock by luminance. It was 100 more in the channel sum. The bridge is a warm timber, with
  red over blue by more than 20, and its channel spread is under the ore's and over the rock's.
  The road is paler than the bridge: its channel sum is more than 80 over the bridge's, and it is
  lighter by luminance. The old bridge was a light wood with red over 160 and over blue by 80. The
  test is `the_minimap_colours_say_what_the_types_are`. The 50-apart rule did hold with the muted
  colours. The closest pairs are grass and ore, and grass and bridge, at 51 to 53. Grass is
  81, 84, 27, ore is 130, 76, 44 and the bridge is 70, 34, 26. Since fix round 0 of WP11.6e the
  rule holds for the four ore fill levels too, each against every other type, on the minimap (at
  least 50) and as texture mean (more than 25). The closest are every level against the grass, 51.9
  to 53.4. For that the empty and the low levels moved off the bridge's dark red-brown. Empty is
  (102, 60, 68), a dusty rose-brown, then (116, 56, 56), (124, 66, 50) and the full ore
  (130, 76, 44). 
  **Join J3b (17-12-2026):** the bridge deck in 3D is (88, 40, 30), the same red-brown timber a
  little lighter; its minimap colour stays (70, 34, 26) through the `minimap` override (within 40 of
  the deck's texture mean, `the_minimap_colour_stays_near_the_look`), because (88, 40, 30) lies under
  50 from the ore levels on the minimap. Cause: measured by their texture (J3), the painted Meridian
  vehicles were 10.7 to 12.0 dE from the old deck under the day and overcast lights (54 cases under
  the body limit of 12, plain and at the occlusion mean). With the new deck the smallest body dE on
  the generated bridge is 15.0 (Meridian) and 16.8 (Veyran) over all four lights, plain and at
  occlusion 0.85, and no case is left on it in a structure's shadow. The photo deck is 2.8 to 4.2 dE
  from it (it was 3.1 to 4.8).
  **Join J3c (17-12-2026):** the last case under the body limit was the Veyran gunboat on water
  (overcast at occlusion 0.85: 11.96; day at 0.85: 12.41). The water tone and the limits stay; only the
  gunboat's camo base moved, from (150, 162, 176) to (158, 162, 170), a warmer Veyran grey
  (`assets/design/model_paint_vehicle.ron`). Measured on its smallest body dE on water, worst light:
  lighter (162, 174, 188) made it worse (11.82); warmer (156, 162, 172) 12.47, (158, 162, 170) 12.71,
  (160, 162, 168) 12.86. With (158, 162, 170) every gunboat case on every ground in every shipped light,
  plain and at 0.85, is at least 12.5 (`the_gunboat_keeps_half_a_unit_over_the_body_limit_on_every_ground`),
  and no other set v6 file changed. Since WP11.19a its base is (186, 190, 218), a pale cool grey, for the moving water
  ([`water_look.md`](water_look.md)).

* **Readability against units** (WP11.6e, `crates/sf_render/tests/terrain_readability.rs`):
  every Meridian and Veyran unit model named in `unit_defs.ron` (27, read from the file; neutral
  and Network models are left out), all three levels of detail, each seen at the camera pitch of the
  zoom 0.30 and 0.12 views (`camera.ron`) over eight headings, as the engine renders the faces the
  camera sees (weighted by their area projected toward the eye) (loaded by the engine's
  own glb loader, lit with `Lighting::default`) against every terrain texture as the terrain
  shader renders it (lit as level ground) and every ore fill level: the mean body colour is at
  least 12 apart (CIE dE76; 12 is chosen, about five just-noticeable differences, not fitted), no more than half the body area lies within 12 of the terrain
  mean, the 5th-percentile texel is at least 8 away, a team stripe (all eight player colours)
  at least 30, and no Meridian or Veyran paint is within 12 of a ground colour. The numbers
  are in the PR and `docs/art-style.md`.
  For a textured model the body colour of each triangle is the mean of nine nearest-texel samples (the
  centroids of the triangle cut in three along each edge, `TEXEL_SAMPLES`/`texel_body`), not a full raster of
  its texels. So a margin of a few tenths of a dE above a limit is not a firm pass; how large that sampling
  error is has not been measured (a comparison against a full raster on one model is owed).

* **Soft borders.** The terrain shader reads one index texel per gameplay cell (the
  texture array layer and the style bits) and blends the four nearest cell centres.
  The blend is a ramp of `edge.ramp_m` (2 m) centred on the cell border, so the middle
  of every cell stays pure and a border is two metres soft (the ramp is never narrower
  than a pixel, so a far zoom does not alias). The border **wobbles** by up to
  `edge.wobble_m` (0.7 m, value noise in world space, fading to nothing at the cell
  centres so the picture stays continuous), which turns the corners of a staircase
  of cells (the generated road) into rounded, irregular shapes instead of a
  chessboard. **Cost:** the four index `textureLoad`s run for every pixel. Where the
  four cells agree the shader takes one texture sample; in a border it takes four,
  plus two `value_noise` calls, an `fwidth` and a `smoothstep`. A GPU shades in 2x2
  quads, so in a quad that straddles a border both paths run. No extra pass, no extra
  vertex data.
* **Water.** A `flat` style is lit as level ground: the slope of the river bed does
  not shade the water (WP11.19c: the water now lies lower than the land, see "Bank, bed and flat squares" below). A `liquid`
  gets a shore. The bridge is flat as well, and so lies like
  a deck over water. This is the bed; the moving water over it is a pass of its own
  ([`water_look.md`](water_look.md), WP11.19a), and then the foam that lies still is left out.
* **The shore (WP11.18c4)**, numbers in `edge.bank`, `edge.shore` and `edge.shore_amount`. It was a light rim all along. Now the land beside the water is wet dark
  earth, the bed shows through the water at its edge, and the foam is a thin line in pieces, over about `foam_share` of the length; nothing there is lighter than the foam.
  A noise moves all three together by up to `ragged_m`, and nothing where the blend of the two cells ends, so the open water and the land beyond stay what they
  are. Seen from far the line grows faint instead of flickering (`a_shore_has_a_dark_bank_and_broken_foam`).
* **The deck of a bridge (WP11.18c4)**, numbers in `terrain_look.ron` `deck`. With the splat tiles a bridge is planks across it, whichever way it runs
  (`the_planks_lie_across_the_bridge`; `a_bridge_runs_from_road_to_road`: from its cells, one answer a bridge). Without the tiles, or without `deck` in the manifest, it
  is the painted look whatever these numbers say, and from two metres off the deck every pixel is what it is beside a painted one (`nothing_beside_the_deck_changes`).
  * **Its outline** is that of its cells, crisp and straight over water (`the_deck_ends_on_the_line_of_its_cells`); where it ends on land torn earth lies over it.
  * **The tile** (`sf_terrain_gen` `deck.rs`, `terrain_gen.ron` `deck`) begins and ends in a gap and has its joists at the same places in every row. So the engine moves every next
    tile along the planks by whole joists, begins it at one of four gaps and turns its order about, and no board is cut (`a_tile_of_planks_may_be_moved_by_a_joist`). Each plank has a tone by its place in
    the world, and four metres of planks do not come back (`the_planks_do_not_repeat`).
  * **Under its torn ends** the ground is that of the land beside, all over, also at the corners by the water (`no_hole_shows_at_the_torn_ends`).
  * **A beam** with posts lies along water only, a little lighter than the planks and no white line, with its shadow on them; the water beside the deck is
    dark (`the_beam_lies_along_water`). The deck top is drawn flat: nothing stands in front of a unit. Since WP11.19c the kerb, posts, rope, floats and cheeks of the
    wooden kit stand on the map as models ([`bridge_kit.md`](bridge_kit.md)); the painted beam is then only `deck.kit.beam_m` wide (0.12 m).
  * **The lanes** of the road run on over it, a little paler, with mud dragged in (`the_lanes_run_over_the_deck`, `a_bridge_has_lanes_without_a_road`).
  * **Its colour** is old warm grey-brown timber, held from five sides (`the_deck_keeps_away_from_the_team_reds_and_the_other_grounds` and the body tests): no lighter than the road, so
    that a bridge is not the brightest thing on the map; no redder than the road (the first deck, red-brown, had the hue of a team); 30 dE from the red and vermilion stripes; 12 from every body in
    the sun; and no darker, because of the men in a structure's shadow (`MEN_IN_SHADE_DE`).
    The colour the body tests take for it (`SplatSet::deck_texels`) is the one the shader draws (`the_deck_has_the_colour_the_body_tests_take_for_it`), but without the damp strip of 0.9 m along the
    beam: that is darker, and no test measures men on it.
  * **One exception to "ground types are 15 dE apart"**: the deck and **rock**, 8 (`DECK_FROM_ROCK_DE`), and no other pair of grounds; moving water has limits of its own ([`water_look.md`](water_look.md), "What is held"). A bridge is told by its planks, its beams and its place over water, not by
    its colour, and rock lies under no bridge and nobody crosses it. With 15 from both road and rock, a search over the colours up to the lightness of the road found none that keeps
    the men in a structure's shadow apart.

* **Ore ground (WP11.11j4a).** Chunks of orange, faceted ore stone with dark gaps, in marbled strands, on the bare
  earth. Drawn by `terrain.wgsl` `eval_ground` when the splat tiles are loaded; without them (`--splat off`,
  `--terrain-photo`, a manifest without `ore`) ore is the painted `Flecks` look, bit for bit as before.
  * **The tile** `assets/terrain/splat/ore_*.png` comes from `sf_terrain_gen` (`ore.rs`, numbers in
    `terrain_gen.ron` `ore`): four size classes of stones are placed in strands (50 % of the tile; stones up to 1.2 m across in heaps, open brown earth between), each stone is cut by
    planes, so it has flat faces and edges; colour runs from rust to amber by strand, stone and face; deep gaps get
    little light. Integers only. A of `ore_nr.png` holds the **rank** of the stone: 0 is the last to go, 255 the
    first, and every rank has the same share of the tile.
  * **How much ore is left** is the `fill` of the level (0, 0.36, 0.70, 1.15): a stone shows while its rank is under
    the fill, so 0, 36, 67 and 100 percent of the tile are covered and a field loses whole stones, here and there, and
    the others stay where they are (`a_field_loses_whole_stones_and_the_others_stay`, `the_rank_of_the_ore_is_its_share_of_the_tile`).
  * **Under it lies the bare earth** (`earth_cracked`) of the grass family (ore is a member of the family while its tile is on) with
    a little ore dust, so there is no edge between field and surroundings: the empty level is within dE 4 of
    `earth_cracked`. The ore band of `terrain_weights.ron` reaches 255 (it was 180). The outline of a field is frayed
    by two noises (`the_edge_of_a_field_is_ragged`).
  * **No grid**: a noise with a point every `patch_cell_m` picks one of a few offsets of the 4 m tile, and every other
    patch takes the tile turned (its axes swapped), so the heaps do not lie in rows. Where two patches meet the higher
    stone wins, which keeps most stones whole; a seam can still cut one
    (`the_ore_tile_does_not_repeat_in_the_field`).
  * **`--splat off`** gives back the painted ground, but the minimap keeps the new colours of the levels: they are one
    set of numbers in `terrain_look.ron`, whichever ground is drawn.
  * **Calm from afar**: from the start zoom the tile is sampled up to `1 + far_blur` times coarser.
    Shimmer (standard deviation of a pixel over quarter-pixel shifts of the camera) against the painted ore: 1.77
    (on the Windows machine it was built on; 1.84 in CI on Linux) against 1.99 at zoom 0.3, 2.32 / 3.06 at 0.45, 2.73 / 4.21 at 0.6, 3.06 / 4.66 at 0.8
    (`the_ore_shimmers_no_more_than_the_painted_ore`).
  * **It is stone, not lava**: no emissive term, a small warm specular, no texel lighter than luma 180.
  * **The colour of the stone** is written once: `stone_color` in `terrain_look.ron`, read with
    `TerrainLooks::stone_color` (a harvester's load and the crystals are to use it); a test holds it to the tile.
  * **The minimap** colour of a level is the mean of what the cell shows, within 3 steps, from earth (121, 91, 62) to
    (141, 82, 36). The orange is a little to the yellow side and dark on purpose: the vermilion stripe of the
    colour-blind palette must stay 30 from it in every light.
  * **Cost**: a screen full of ore at 1920 x 1080 takes 1.02 ms GPU time (1.27 with 4 samples), as much as a screen of
    grass (1.07 / 1.32); the painted ore took 0.32 (0.54). The earth under a full field is not worked out (that was
    0.5 ms) (`what_the_ore_ground_costs`).
  * Every other ground is the same bit for bit (`only_ore_is_drawn_differently`).
  * The photo ore tiles of the dev switch stay graded onto the old minimap colours (literals in `terrain_photo.rs`);
    they come from an external source and are not part of this look.
* **Road and rock (WP11.18c3).** Packed earth with small stones pressed in, and warm grey-brown stone: a few large slabs among
  rubble, with some earth in the gaps. Both lie over the grass family by the same shader path as the ore (`eval_ground`; the
  numbers of a ground are six vectors in `TerrainParams.grounds`, in the order ore, road, rock), so what is said above of rank, fill,
  repeat break and coarser sampling from afar holds for them too. Without the splat tiles, or without their entry in the manifest,
  they are the painted looks bit for bit (`only_road_and_rock_are_drawn_differently`). Movement, building and the minimap do not change.
  * **The edges** are frayed by two noises, 1.5 and 0.45 m for the road, 3.0 and 0.8 m for the rock: over 2 m of a straight border the
    edge moves by 0.12 and 0.32 m (standard deviation, median), at most 2.6 m from the cells (`the_borders_are_frayed_and_do_not_repeat`).
    At the foot of the rock the large slabs go first and rubble on darker earth is left.
  * **Where the rock ends** is worked out once per map (`rock_line::build`, WP11.20d-2) into a texture of a byte a metre (binding 14): the outline of the
    cells rounded off and wandering, at most `most_m` from their border. On the rock stand the outcrops of [`ground_dress.md`](ground_dress.md).
  * **Where the road runs** is worked out once per map from its cells (`road_map::build`) into a small texture, a texel per metre (binding 12):
    how far inside the smoothed edge, how far from the middle of the lane, and the way across. A staircase of cells is a slanting
    road; a road of more than `lane_m` (6 m) gets more lanes; the line runs on over a bridge (`joins`).
    Where a road has no one direction (a crossing, a junction, a square yard) it has no bands and no strip, and they fade out over 3 m
    towards it (`crossings_junctions_and_yards_have_no_bands`); a bend keeps them (`a_bend_keeps_its_bands`).
  * **Wheel bands** (`lanes`): two darker, slightly sunken ruts (lighter bands where the ground is dry, until WP11.18c2 everywhere) 2.1 m apart along every lane, a darker damp strip between them. They
    wander by up to `wobble_m` and are worn away in places (`broken`); both are worked out into the map of the roads. On a straight road the lines of the ruts are
    darker than the strip between them and the road beside them, whichever way it runs (`the_wheel_bands_follow_the_road`). The light of half-metre lines along the
    road spreads by at least 4, and by more than that of lines across it; until WP11.18c2 the limit was 1.5 times as much, but water and stones now lie across the ruts.
  * **The colour of the road** is held from three sides: 15 dE from bare earth (lighter), 30 from the vermilion stripe in a structure's shadow
    (30.3 in `day`: not more orange), 15 from rock.
  * **The colour of the rock** is held from two sides: body limit 12 in a structure's shadow (12.3, the Meridian rifleman in `neutral`: no darker) and
    the pink stripe (204, 121, 167) at 30 (31.4 in `clear_day`: no greyer; the first, greyer tile had 29.8 in `day` and 29.2 in `clear_day`). No unit but aircraft can be over rock
    (`no_unit_stands_on_rock`), but the limits hold all the same. A tile contrast over 17 takes the 5th-percentile texel under 8.
* **Ground in use (WP11.18c2).** `sf_game::wear_feed` writes the wear map from the snapshot, by the `wear` block of `decal_look.ron`. Presentation
  only: nothing goes back to the simulation.
  * **Skirt**: round every structure the player sees the ground is trodden, from 0.42 at the wall to nothing. How far out is uneven (WP11.18c4): the side of the way out has the whole
    reach (3.2 m and up to 1.8 more), the back about a fifth of it, the other two something between by a hash of the place; round a corner it is narrower, and it swells and shrinks slowly along the wall
    (`a_skirt_is_wide_in_front_and_thin_at_the_back`). A tongue of up to 3 m goes on along the way out: through the door or dock, else towards a road within 24 m, else towards the owner's nearest structure
    (`a_skirt_is_ragged_and_reaches_for_the_road`). The mud at the walls follows the same sides.
  * **Ruts** (WP11.18c4; `wear.rut` says how they come, `splat.ruts` how they look): two bands, as far apart as those of the road, where tracks and wheels really drove. Each pass adds a share of the depth still missing. A pass within 0.7 m of the
    track that lies there deepens it, any other wears it away, so much-used ground keeps the ruts of its commonest way and no tangle (`ruts_lie_where_vehicles_drove`). They are unequally deep, and a little water stands in the
    deepest pieces, within the 4 % of the puddles (`ruts_are_two_dark_bands_along_the_track`). They lie in the open ground only: a road has its own. Like the traffic they are not saved.
  * **Paths** (0.30, 2.5 m wide) join the structures of one owner by the shortest net without a stretch over 48 m, and a refinery to the nearest
    ore the player has explored (`the_paths_are_the_shortest_net`).
  * **Traffic**: a soft disc of 1.2 m every 1.2 m, 0.055 for tracks, 0.03 for wheels, 0.005 for boots, nothing for what hovers, floats or flies
    (`ten_passes_of_a_tank_wear_the_ground_to_the_cap`).
  * **Mud only where use is heaviest**: everything stops at `cap` 0.42, under `wear_mud_start` 0.45, but for the block `wear.mud`: within 1.7 m of the walls,
    3.4 m of the dock of a refinery and on the way of its harvesters, and under their wheels, wear goes on to 0.54 (`only_the_heaviest_use_makes_mud`). It does so in torn patches
    of a noise, between dry spots on a turned grid of 3.4 m. These keep it off at least 4 of any 36 m2, so nowhere, also not at the dock, does a vehicle of 6 x 6 m stand wholly on mud
    from use (`no_vehicle_stands_wholly_on_mud_from_use`: every place of a map of 1024 m, as if trodden to the end). It is a picture: the simulation knows no mud. The mud of the map has its own limit (`no_patch_of_mud_is_large`).
  * **Ploughed plots** (WP11.14g, `wear.field`): the plots a map's props file lists lie there from the start in furrows 4 m apart, from 0.42 to 0.20, with a ragged rim, a bend and
    stretches worked less. They are the map's, like a road, so they do not wait to be seen and come back with fresh ground (`a_ploughed_plot_has_furrows_from_the_start_and_keeps_them`). No water stands on them until units wear them further:
    where the shader would put a puddle (`wear::puddle_near`, the same grid as `terrain.wgsl` `puddle`) a tuft of grass stands in the furrow (`ground_kept_dry_where_puddles_would_lie_has_none`).
  * **Fog**: what is not seen wears nothing (`what_is_not_seen_wears_nothing`); what is worn stays.
  * **Not saved**: after a load the skirts and paths come back with the first frame, the traffic does not (`a_loaded_game_has_the_ground_of_its_own_structures_only`). The base then stands
    there at once, where it was built one by one, so its tongues and paths may run otherwise than before the save.
  * **Another player's sight** or an earlier tick, both in the viewer of a replay, starts with fresh ground, so it shows nothing that player does not know
    (`another_sight_or_an_earlier_tick_starts_anew`).
  * **Upload**: squares of 32 m that changed, at most 16 KiB a frame (`a_frame_uploads_little_and_only_what_changed`).
  * **Puddles** (`splat.puddles`) lie on ground worn over 0.18, one or none in every 6 m of a turned grid, on at most 4 % of any 16 m
    (`the_wet_places_stay_few`). Each is two pools that run together, with a torn outline and more of the sky on the side of the sun (WP11.18c4). No rain falls.
  * **The road** has soaked stretches where its slow noise is low: both ruts dark, the lower one with brown water in pieces, water in the low places of the strip, stones standing out of it. It takes
    at most 4 % of any 16 m, also on crossings and yards (`standing_water_on_roads_stays_few`). Mud is dragged in from its sides. `lanes.lift` makes the dry road lighter by what these take.
    Where the road loses its one direction (a crossing), the share of open ground that holds water comes in over `left` 0 to 0.35 (the strip and ruts
    fade over 0.05 to 0.3, the same middle), so the water has no hard edge there (WP11.18d; not yet judged in a picture).
  * **Standing water in a ditch** takes its colours and numbers from `splat.standing` (`deep`, `silt`, `scum`, `ripple`, `sheen`, each 0 to 1;
    `the_shipped_splat_look_is_pinned`, `splat_look_validation_rejects_bad_values_and_names`). The wear it starts at stays in `terrain.wgsl` (`STANDING_FROM`).
  * **Rock** has seams of dark damp earth where its slow noise is in the middle, with moss on one side; `seams.lift` keeps the mean.
    Where two patches of the tile meet in a seam, a slab that lies in one of them stays whole (`a_slab_in_a_seam_stays_whole_where_patches_meet`); the sides of a seam are torn by
    a coarse and a fine noise askew to the map (`the_sides_of_a_seam_are_torn`). They can still cut a slab, but not along a straight line. Under the rock lies bare earth up to half a
    metre before its border, no grass (`between_the_stones_of_a_rock_lies_earth_and_no_grass`) (WP11.18c6).
* **Photo tiles for every land type and the ore levels** (WP11.10a, still behind `--terrain-photo`; numbers in
  `docs/pipeline/terrain.md`). `terrain_photo.ron` now has eight tiles: grass, road, rock, bridge (the bridge is
  an ordinary layer of the ground array, not a model) and four for ore, one per fill level
  (`level: Some(0..3)`, numbered as `terrain_look.ron` `resource`). Water stays generated. The shader's layer
  table maps the types to layers 0 to 5 and the ore levels to the layers after them (6 to 9, the level texels
  of `terrain_look`); the plain ore layer (a map without ore state) takes the tile of the highest level.
  Every tile's mean is the minimap colour of what it stands for (the type's, or the level's), within 0.5
  (measured 0.00 to 0.01), so the within-40 rule and the 50-apart minimap rule are unchanged and the four
  levels stay apart on the map (tile means 13.1 to 40.2 apart, fleck-bright share 0, 4, 8.6 and 13 % of the
  texels). The four ore tiles share one ground; the stones that stand highest in its height map turn
  fleck-coloured, more of them per level. Ore uses four tiles, not two blended by the fill: see
  `docs/pipeline/terrain.md`. The repeat fix patch size is now 8 m (was 12 m, WP11.10-0): with 12 m the
  road kept a grid strength of 0.115 against the bar of 0.10; with 8 m every tile but the bridge is below it (largest 0.075). The bridge measures 0.188 with the same measure: a known miss (cause not found), held to a bar of 0.20 so that it cannot get worse; 11.10b must close it or Tijmen must accept it before the photo look becomes the default.
  Presentation only; no sim data.
* **Photo tiles** (WP11.10-0, a spike behind the dev switch `sf_game --terrain-photo`; findings
  `docs/pipeline/terrain.md`). `assets/config/terrain_photo.ron` names the types (then grass and road) that are
  drawn from a PNG tile of `assets/terrain/` (1024 px, `tile_m` = 8 m per repeat) instead of the generated
  128 px look, and the three-step repeat fix. The tiles are made by `tools/terrain/build_tiles.py` from CC0
  sources; each one's mean is graded onto the colour of its type in `terrain_look.ron` (so the minimap colour
  stays, and the within-40 rule holds with distance 0). The tiles are in a second texture array; without the
  switch the shader takes the old path. The picture was measured bit-identical once on a DX12 adapter against origin/main (not a committed test); the existing golden screenshot tests, which CI runs on the software adapter, show the off path within their tolerance (measured max channel 0), and the committed guard is a unit test that no set means photo_on = 0 and no layer mapped. Presentation only; no sim data.
* **Generated splat tiles** (WP11.12r, wired by WP11.11j1 behind `--splat on|off`, default `on` when enabled in `terrain_look.ron`).
  `assets/terrain/splat/` holds five tileable sets, the ore ground (WP11.11j4a), the road and the rock (WP11.18c3) and the deck of a bridge (WP11.18c4) made by `tools/sf_terrain_gen` (no photos):
  `grass_green`, `grass_dry`, `earth_cracked`, `mud`, `stone_pebbles`, 4 m per repeat, albedo with the height
  in alpha plus a normal/roughness tile (packing: `assets/terrain/splat/README.md`). The minimap keeps each
  type's fixed colour from `terrain_look.ron`; it does not sample the tiles (decision 18-12-2026). The splat
  mix is set per map by 11.11j1; `mix_pct` (84/10/3/2/1 %) is a check value only: that mix, blended from the
  tiles' linear-light far means in linear light, lies within 12 RGB of the grass colour (81, 84, 27) and at
  least 50 RGB from every other type's minimap colour and every ore level (measured 8.6 and 52.3, ore level 0
  binds; `the_check_mix_reads_as_the_grass_type`). j1 gets a per-map bound instead (far mean of the map's
  grass area within 20 RGB of the grass colour and at least 40 from every other type), to be confirmed
  against j1's code. The plan's shares (45/25/15/5/10 %) put the mix 26 RGB off the grass colour, so the
  green and dry grass means sit at the low-blue edge of the plan's tolerances. Each
  layer's mean and contrast are those of the 11.12r plan table (`layer_means_and_contrast_hit_the_plan_table`).
  Presentation only; no sim data.

## Weight mask of the grass family (WP11.11j0)

`sf_data::terrain_weights::generate` turns a loaded `Map`, `TerrainTypes` and `TerrainWeights`
(`assets/config/terrain_weights.ron`, compiled in via `TerrainWeights::embedded()`) into an RGBA8
weight mask at 1 texel per metre (`width = map.width()`, `height = map.height()`, rows along `+z`).
It is a pure CPU function called by `Renderer` when terrain splatting is enabled (WP11.11j1).

### Channels

| Channel | Layer | Meaning |
|---|---|---|
| R | `grass_dry` | Dry grass weight (0..=255) |
| G | `earth_cracked` | Bare earth weight (0..=255); trodden soil since WP11.18c3, the name is the old one |
| B | `mud` | Mud weight (0..=255) |
| A | `stone_pebbles` | Stone/pebbles weight (0..=255) |
| remainder | `grass_green` | `255 - (R + G + B + A)` |

**Bare earth and mud are plain grass for movement and building**: they are a picture on cells of type grass, and `sf_sim` does not know them.

The mask is computed for every texel, including road, water, rock and ore cells, so bilinear
filtering never produces a green rim at a border. Which cells use the mask is the reader's rule.

### Rules (shipped `assets/config/terrain_weights.ron`)

After converting `map.height_scale()` once to integer millimetres (`scale_mm`), everything uses
integer and hash maths only (`Fnv1a64` -> PCG32 `Rng`, `u64::isqrt`):

* **Seed:** `20261220` (no per-map seed in the map format).
* **Slope (stone):** `from_permille: 450`, `to_permille: 700`, `max: 255`. Flat shipped maps
  (`m1`, `m2`) have stone share 0.
* **Bands (distance to 4 m gameplay cells, rounded corners):**
  * near `["road"]` -> `EarthCracked`, `reach_dm: 30`, `max: 200`
  * near `["road"]` -> `GrassDry`, `reach_dm: 80`, `max: 150`
  * near `["water"]` -> `Mud`, `reach_dm: 60`, `max: 230`
  * near `["ore"]` -> `EarthCracked`, `reach_dm: 50`, `max: 255` (180 before WP11.11j4a: the ore band now fades into the cracked earth by one step less, the five weight-mask pins moved with it, measured by putting 180 back)
* **Patches** (value noise, fixed-point smoothstep; broken ground, WP11.18c1). Every patch has `warp_m: 9` and `octaves: 3`:

  | Layer | `period_m` | Permille | `max` | `salt` | `turn_deg` | Meaning |
  |---|---|---|---|---|---|---|
  | `GrassDry` | 28 | 590..770 | 220 | 1 | 23 | dry stretches of their own |
  | `GrassDry` | 19 | 560..705 | 225 | 2 | 38 | ring of dry grass round the earth below |
  | `EarthCracked` | 19 | 660..815 | 235 | 2 | 38 | bare earth |
  | `EarthCracked` | 23 | 710..810 | 200 | 3 | 42 | ring of earth round the mud below |
  | `Mud` | 23 | 760..890 | 200 | 3 | 42 | mud |

  Two layers may share a salt, but only with the same `period_m`, `warp_m`, `octaves` and `turn_deg`: it is the same noise with other bounds, so the
  one lies round the other. `turn_deg` (WP11.18c3) turns the lattice of a noise against the map, so that no row of patches runs along the
  axes; 0 = not. `warp_m` bends the
  place of the lookup by two noises of its own (half the period, three octaves), at most that many metres each way; 0 = not,
  which leaves round blobs. `octaves` is 2 or 3, each half the period of the one before.
* **Fields** (`fields: (period_m: 80, shift_permille: 170, salt: 4)`): one slow noise lifts or lowers every patch noise
  together, so there is calm and broken country. Left out = none.
* **Left out, the three new keys give the masks of before bit for bit** (`rules_without_the_new_keys_give_the_old_masks`), and `turn_deg` 0 those
  of WP11.18c1 (`rules_without_a_turn_give_the_masks_of_before`).
* **Per layer:** maximum across its sources.
* **Sum rule (fixed priority):** `stone`, then `mud`, then `earth`, then `dry`; each clamped to
  `left` (starting at 255). `green` is the remainder.
* **Threads:** the rows are shared out over up to 8 threads; the mask is the same for any number (`the_mask_is_the_same_for_any_number_of_workers`).
* **Mud stays small:** away from the water the largest patch is 265 m² on `m1` and 225 m² on `m2`, all of it 1,341 and 1,984 m², with room for 6 and 10
  vehicles of 6 x 6 m; held to 270 m², 10 places and 1 percent of the map (`no_patch_of_mud_is_large`). Before the noises were turned the largest was 193 m² on both.
* **Not an input:** ore fill level (dynamic sim state), vehicle wear (j1/j3), fog of war.

### Measured pins (`crates/sf_data/tests/terrain_weights.rs`)

| Map | FNV-1a | Shares permille `[green, dry, earth, mud, stone]` | Before the turn (WP11.18c1) | Before WP11.18c1 |
|---|---|---|---|---|
| `generate_cells(64, 64, 1)` | `0xd7b5892c67a5fda0` | `[522, 243, 130, 72, 31]` | `[534, 229, 128, 75, 31]` | `[733, 102, 64, 68, 31]` |
| `generate_cells(64, 64, 7)` | `0x61d81903a8840b04` | `[518, 246, 133, 70, 31]` | `[533, 231, 130, 73, 31]` | `[731, 102, 67, 66, 31]` |
| `assets/maps/test64` | `0xa1be2d72908d7077` | `[300, 120, 286, 176, 116]` | `[316, 122, 278, 166, 116]` | `[423, 65, 242, 152, 116]` |
| `assets/maps/m1` | `0xe1f682ed4f2bfb27` | `[603, 240, 110, 44, 0]` | `[624, 228, 104, 41, 0]` | `[781, 126, 54, 37, 0]` |
| `assets/maps/m2` | `0xbc6f6c987f9c21d1` | `[573, 223, 113, 89, 0]` | `[590, 219, 102, 86, 0]` | `[738, 123, 55, 82, 0]` |

The two "before" columns of `m2` are of its older ore layout (one ore field of each base moved two cells in WP15.1f).

Release timing on a 1024 m map (`generate_cells(256, 256, 1)`): **173 ms** once per map load with the turned noises on up to 8 threads (WP11.18c3); on one thread 687 ms once per map load with the broken ground of WP11.18c1 (FNV
`0x96da891057d792ef`, shares `[671, 195, 87, 26, 19]`), 1038 ms before two layers on one noise shared its lookup; WP11.11j1 measured
180 ms with the three even patches, in another session. `m1` is a seventh of that area.

### Validation ranges (`crates/sf_data/src/terrain_weights.rs`)

`deny_unknown_fields` is set on every struct:

| Key | Range |
|---|---|
| `seed` | any `u32` |
| `slope.from_permille`, `to_permille` | `0..=4000`, `from < to` |
| `slope.max`, `bands[].max`, `patches[].max` | `0..=255` |
| `bands` | 0..=8 entries; `near` 1..=6 unique names; `layer` not `GrassGreen` and not `StonePebbles`; `reach_dm` `5..=160` |
| `patches` | 0..=8 entries; `layer` not `GrassGreen`; `period_m` `4..=256`; `from_permille`/`to_permille` `0..=1000`, `from < to`; `salt` unique per layer, shared between layers only with the same `period_m`, `warp_m`, `octaves` and `turn_deg`; `warp_m` `0..=32`; `octaves` 2 or 3; `turn_deg` `0..=89` |
| `fields` | `shift_permille` `0..=500`; when over 0: `period_m` `4..=256`, `salt` not that of a patch |
| `check_against(types)` | every `near` name is a known terrain type |

### Mutations verified (plan §8)

| Mutation | Test that fails |
|---|---|
| Slope uses only `gx` | `the_slope_reads_both_axes` |
| Slope bounds swapped | `flat_ground_has_no_stone_and_steep_ground_is_all_stone` |
| Band distance uses Chebyshev (`max(dx, dz)`) | `a_band_is_round_at_a_corner` |
| Band reach read as metres, not decimetres | `a_band_is_full_on_its_cell_and_falls_to_nothing_at_its_reach` |
| Terrain layer read as `(z, x)` | `the_m2_mask_is_pinned` |
| Sum rule takes dry first | `the_weights_never_pass_255_and_stone_goes_first` (strengthened with steep-slope + road-band texel) |
| Seed left out of hash | `patches_follow_the_seed` |
| Channels G and B swapped | `a_band_is_full_on_its_cell_and_falls_to_nothing_at_its_reach` |
| `reach_dm` of water band 60 -> 61 in RON | `the_shipped_rules_are_these_numbers` |
| An `f32` multiply added in patch code | `the_generator_uses_no_float_after_the_scale` |

### How j1 and j2 read it

* **j1 upload:** call `generate(map, &types, &TerrainWeights::embedded())` in
  `Renderer::set_terrain_with`; upload `bytes()` as linear `Rgba8Unorm`, with box mips, linear
  filter, clamp to edge (4 bytes/m² + 1/3 for mips).
* **j1 shader:** sample at `world_xz / vec2(width, height)`, `green = 1 - (r + g + b + a)`,
  skip layers under 0.02, height-blend using albedo alpha where the index texel is in the grass
  family. Wear map stays a separate R8 stamped by j3.
* **j2 tufts:** `leading(x, z)` at scatter time on the CPU picks the kind of tuft: see "Grass tufts" below.
* **Minimap/far colour:** `shares()` combined with `splat_manifest.ron` `far_mean`.

## Terrain splatting (WP11.11j1)

Presentation only (`sf_sim` and checksums untouched). Loads the 5 committed 512 px splat sets
(`assets/terrain/splat/splat_manifest.ron`) via `sf_render::terrain_splat::SplatSet`, consumes
j0's RGBA8 weight mask (`sf_data::terrain_weights::generate`), and keeps a separate
`Rgba8Unorm` wear map (`sf_render::wear::WearMap`, 1 mip): red is the wear, zero at load and written by the game ("Ground in use" below);
green is the slow noise of the ground's colour, made once per map (`slow_field`; the fields of the grass family, in the cells of ore, road
and rock their own light and dark), so that no pixel works those noises out (WP11.18c2);
blue and alpha are the ruts of vehicles in the open ground (WP11.18c4): how far off the middle of the track lies, and how deep the ruts are.

* **Config (`assets/config/terrain_look.ron` `splat`):** `enabled: true`, `family: ["grass"]`,
  `height_sharpness: 0.10`, `normal_strength: 1.0`, `specular: 1.0`, `ambient_specular: 0.5`,
  `min_roughness: 0.45`, `specular_aa: 0.5`, `detail_from_m: 120.0`, `detail_until_m: 320.0`,
  `wear_mud_start: 0.45`, `repeat: (far_scale: 0.137, far_amount: 0.45, ...)`, and since WP11.18c1:
  * **Fields** (`vary_*`): two noises (`vary_cell_m` 61, `vary_fine_m` 13 with share 0.4) take the ground towards `vary_warm`
    (1.36, 1.19, 0.96) at the high end and `vary_cool` (0.84, 0.92, 0.98) at the low end, by `vary_amount` 1.0; nothing in the
    middle. The cool end is for **green grass only** (`only_green_grass_takes_the_cool_end`): earth or dry grass that much darker comes under the
    body limit of 12 (earth 7.9 to 12.5 in all lights but the two dusks). The warm end is for grass, green and dry (WP11.18c3): warm bare earth comes within 11 dE of the road. `the_ends_of_the_fields_keep_the_body_limit` holds the rest over 12 in every light (in the sun; the ends have not been measured in a structure's shadow), and the team stripes over 30.
  * **Fray** (`fray: (coarse_m: 1.9, fine_m: 0.45, amount: 4.0)`): two noises push the shares of the layers about, most where a layer
    weighs half, one split at a time (bare against grass, mud against the other bare ground, dry against green), so a tear shows
    the neighbour and never a third layer. Both noises stand askew to the metres of the mask and to each other: on one grid
    the tears line up into square steps. 0 = the smooth border of the mask.
  * **`mud_sheen: (0.55, 0.36, 0.22)`**: what mud leaves of the light it reflects, sun and sky. With all of it wet mud mirrors the blue
    sky and reads as slate beside the earth (`mud_is_brown_and_not_slate`). The tile is the same, so the body margins on mud are too.
* **Normal encoding & mips:** splat `_nr` images store `R = +X`, `G = +Z` (texel rows downward) as
  `128 + 127 * n`. `nr_mip_chain` decodes with exact `(v - 128.0) / 127.0` (no `+1/255` bias),
  averages 3D normals, re-encodes with `128 + 127 * n`, and writes `detail::toksvig_roughness` into
  B. Weight mask mips (`rgba8_linear_mips`) use rectangular linear floor-box averaging so
  `R + G + B + A <= 255` holds strictly at every mip.
* **Bindings & uniform:** group 1 bindings `0..6` stay unchanged (`decal.wgsl` compatibility).
  Bindings `7..11` carry `splat_albedo`, `splat_nr`, `splat_weights`, `wear_map`, and
  `splat_mask_sampler` (`ClampToEdge`, linear mag/min/mip). `TerrainParams` grew from 256 to 416 B (560 with the ore ground of WP11.11j4a, 624 with the broken ground of WP11.18c1, 880 with the road and the rock of WP11.18c3, 1056 with the wet ground of WP11.18c2, 1248 with the deck, the shore and the ruts of WP11.18c4). Binding `12` is the map of the roads
  (offsets `0..256` unchanged; copied verbatim into `decal.wgsl`). `sun_specular` and `env_specular`
  are copied verbatim from `scene.wgsl`.
* **Blending & borders:** Mishkinis height blend (`WEIGHT_EPS = 0.02`, `RAMP_TOP = 0.08`) runs on
  active grass-family sublayers and on sim-type borders touching a `splat.family` cell; `flat_weight`
  and `liquid_weight` stay on the smooth `w4` border ramp so shoreline foam remains continuous.
  Ore, road and rock with a tile are members of the family while it is loaded.
  Other non-grass interiors and non-grass-to-non-grass borders keep their existing textures and linear
  ramp.
* **Switch & precedence:** `sf_game --splat on|off` defaults to `on` (honouring `splat.enabled`) and
  is mutually exclusive with `--terrain-photo` (photo wins, `splat_on = 0`). `Renderer` defaults to
  `terrain_splat: None` so existing GPU tests stay bit-identical and pay 0 CPU for j0.
* **VRAM ledger:** on a 256 m map 25,777,468 B: 25,165,800 for the nine tiles (each 2,796,200 with mips) and the rest for the weights and the wear; it was 22,850,196 before the deck and the
  ruts (WP11.18c4) and 17,192,260 before the road and the rock (WP11.18c3). The map of the roads is 4 B a square metre more on a map with a road. The wear map is 4 B a square metre since WP11.18c4 (the ruts), 2 before. 16 B dummies when off.
* **Confirmed per-map far-mean bound (`terrain_readability.rs`):** linear-light blend of `far_mean`
  over grass cells sits within 20 RGB of grass `(81, 84, 27)` and at least 40 RGB from all other
  minimap and ore-level colours (`splat_far_mean_of_grass_areas_stays_within_bounds`), since WP11.18c1: `m1` `(87.1, 91.9, 36.3)`
  (13.6 RGB from the grass, 8.4 before), `m2` `(87.0, 91.6, 36.5)` (13.6), `gen64_seed1` `(88.3, 91.3, 38.4)` (15.4).

### Broken ground: what is held, what is not (WP11.18c1)

* **No even carpet.** The least spread (standard deviation of the luma of 4 m blocks) of any 64 m stretch of grass on `m1` is
  2.18 of 255; on green grass alone the fields give 0.78 against 0.34 without them (`no_stretch_of_grass_is_even`).
* **No round blob.** Outline squared over area is 3.2 to 6.0 times that of a disc, 2.26 for mud (`a_patch_is_not_round`; the
  plan asked 2.5 for all).
* **Shimmer** at zoom 0.3 and 0.6 is 1.16 and 1.19 times that of the even ground (the plan asked 1.1). Most of it is the ground
  that lies there: cracked earth alone shimmers 1.36 times as much as green grass. On the same weights the new look is 1.07 and 1.14 times
  the old one; held to 1.15, and the whole to 1.25 (`broken_ground_shimmers_hardly_more_than_even_ground`).
* **Types apart.** In every shipped light the nearest two 16 m windows of open ground, road, rock, water and ore are at least
  15.7 dE apart (held to 15; open ground and road under `neutral`; 20.8 with the painted road and rock of WP11.18c1), and a window of road, rock, water or ore is at most 3.5 dE from the mean of its type (held to 6). **Open ground
  is not within 6**: its patches move a window by 12 to 17.8 dE, held to 18 (`the_terrain_types_tell_each_other_apart`).
* **Cost** (`gpu::ground_cost`, GTX 1650, 1920 x 1080, 4 samples, a screen of grass on `m1` without tufts, light `day`, lowest of three alternating
  runs of seven rounds with another build on the processor): scene pass 1.50 to 1.90 ms at zoom 0.12 and 1.46 to 1.86 at 0.30, so
  **+0.4 ms**, where the plan guessed 0.10. Switched off one at a time at 0.30: the fields 0.13, the fray 0.12, the rest is pixels with more layers.
* **The far mean stops more brown.** The mean of the generated map is just over 40 RGB from the minimap colour of empty ore; a larger
  share of earth goes under it.
* **A margin that hangs by a thread:** the vermilion stripe (213, 94, 0) on `ore1_tile` in a structure's shadow under `clear_day` is at 30.05 against the limit of 30. Any change of
  the ore tile, its dust, the earth under it or that light can take it under. Measure it first.
* **The slow light and dark** of ore, road and rock (`vary_amount`, 12, 10 and 18 % at its ends) is not in the margins of `ore*_tile`, `road_tile` and `rock_tile`: those are of the mean.
  At the ends, in the sun, `the_ends_of_the_fields_keep_the_body_limit` holds bodies and stripes to the limits, with one miss that was there before it was measured: the vermilion stripe on the light end of the ore under
  `dusk` is at 28.4 against 30 (held to 28.3). The noise comes near its end in few places.
* **What the test of `--splat off` proves:** that the tiles set and taken away again give the picture of a renderer that never had them, on the same build. It does not prove that this is the picture of an older build; that
  was compared by hand.
* **Fields end only in the sun:** the two ends of the fields were measured in the sun and not in a structure's shadow.
* **`min_roughness` 0.45** is there because the sky mirrored in smooth ground reads as a cold sheen. It dulls the smoothest quarter of the tiles too: about 27 % of the ore
  tile and 29 % of the mud lie under it. Ore, road and rock have a value of their own since WP11.18c2 (`ground.min_roughness`, still 0.45); standing water goes under all of them.
* **Cost of road, rock and soil (WP11.18c3)**, same test and card, a screen full of one ground at zoom 0.30 in `day`, scene pass, lowest of seven rounds, `main` -> here: grass 1.65 -> 1.55 ms, soil 1.75 -> 1.66, road
  0.69 -> 1.75, rock 0.70 -> 1.61; under `clear_day` road 1.10 -> 1.91 and rock 1.10 -> 1.79. So no ground is dearer than grass with its patches on `m1` (1.77). Road and rock were one painted tile a cell; now the grass family is worked out under
  them at their rim only (inside, where all four cells are of one ground, it is not), with 2 samples of their own tile in the heart of a patch and 4 at its rim, and 1 of the map of the roads. A screen full of ore went from 1.29 to 1.56 ms (four samples, zoom 0.30), because the three
  grounds share one path of the shader; it is still under grass there (1.75 -> 1.63).
* **Cost of the ground in use (WP11.18c2)**, same test and card, zoom 0.30, `day` / `clear_day`, scene pass, lowest of seven rounds, before -> here: ore 1.67 -> 1.46 / 1.83 -> 1.71 ms (the grass under the heart of a patch is not worked
  out; it was 1.29 before WP11.18c3), road 1.74 -> 1.82 / 1.90 -> 1.99, rock 1.61 -> 1.63 / 1.78 -> 1.84, grass 1.55 -> 1.61 / 1.79 -> 1.86, soil 1.66 -> 1.70 / 1.86 -> 1.91, grass of `m1` 1.77 -> 1.90 / 1.99 -> 2.13. At zoom 0.12 road +0.12 to 0.13, rock +0.08 to 0.11.
  In the fight bench it is dearer than the full screens say: GPU p99 7.9 -> 8.9 ms, scene pass mean 3.2 -> 3.7 (three alternating runs; the frame p99 did not rise). Every new piece of the shader costs there, also where
  it does not run: without the seams, the lanes and the wet and muddy places it was 8.05. Branches round the noises gave nothing; the noises of the seams and the lanes replaced by a value that is read anyway gave back 0.4 to 0.6, so baking them is the next saving.
* **What makes this shader dear (WP11.18c6).** Three things cost in every pixel of the ground, also where the code does not run; `the_ground_shader_has_no_local_array_and_calls_its_large_parts_once` holds the first two:
  1. A local array indexed at run time is kept in memory, not in registers: use vectors and `select`.
  2. A function is copied to every place that calls it: call a large part once, and choose its input before the call.
  3. Code behind a switch that is off still counts: the photo tiles are compiled in only when they are on (`override PHOTO`).
     Shores and bridges have a pipeline of their own (`override WATERSIDE`, WP11.18c4): with it are drawn only the chunks of 32 m with a bridge cell, or with both water and land, among their
     cells and the ring of one cell round them, last in the draw list (`terrain_gpu::waterside`, `LodPlanner::set_waterside`). The picture is the one of a map drawn with it everywhere
     (`the_chunks_without_a_shore_need_no_code_for_it`, `no_pixel_of_a_shore_or_bridge_is_drawn_without_its_code`). What only water, a shore or a bridge needs goes behind it.
     **They are made on threads of their own (WP11.11v)**, `sf_render::terrain_pipelines`: the driver takes seconds over each. The renderer keeps them from map to map; a map
     that finds none there waits for what it needs, unless `Renderer::start_ground_pipelines` was called before, which makes all three and lets nobody wait. The third draws the moving water ([`water_look.md`](water_look.md)). Then
     nothing of the ground is drawn, nor what lies on it, until all of it can be (`choose`: the one with shores and bridges draws every map alone, the plain one only a map
     without either; a map with moving water needs the one of the water beside them, because its bed is left out under it; the pictures are the same, `ground_start_gpu`). The one that comes when the ground is drawn already is taken by the next frame (`the_later_pipeline_is_taken_by_the_frames`). Once a ground was
     there, another map waits for what it needs, and another sample count in the middle of a match (the F1 panel) until the ground can be drawn with it (`another_sample_count_never_leaves_a_drawn_map_without_its_ground`). A thread that panics, dies or is not done after ten minutes comes out as an error text. DX12 compiles
     with FXC by name (`Gpu::backend_options`). `SF_GPU_TRACE=1` prints the time of each. **Measured** (GTX 1650, release, DX12, a quiet machine; four alternating runs of this package, with the moving water and the woods in it, and of `main` before those three; before the relief of the craters): the plain pipeline took 3.2 to 4.5 s, the one with shores and bridges 4.8 to 6.3 s and that of the water 0.5 to 0.8 s, **in parallel**; on `main` the first two took 3.0 to 3.4 s and 4.7 to 5.3 s one after the other. Seconds after the program began:

     | | this package | `main` |
     |---|---|---|
     | `--menu start`: something in the window | 1.15, 1.16, 1.16, 1.60 | with the menu |
     | the menu | 2.36, 2.37, 2.39, 2.49 | 15.05, 15.10, 15.59, 16.49 |
     | the scene behind it | 7.30, 7.65, 8.11, 8.48 | with the menu |
     | longest frame after that start, ms | 478, 488, 500, 533 | 390, 402, 414, 607 |
     | `--match`: something in the window | 2.43, 2.45, 2.46, 2.47 | with the match |
     | the match | 7.89, 8.21, 8.25, 8.48 | 13.67, 13.85, 14.08, 14.16 |

     Not measured: a first start with an empty shader cache of the driver (nothing emptied it before these runs), the memory at its peak, and the start with the relief of the craters in it.
     The longest frame here is the step `Scene` of the start behind the menu: 405 to 452 ms of it are `set_model_meshes`, which creates the textures and buffers of all models at once, and most of the rest the pipelines of the sun shadow. The next is the first frame with the scene, 267 to 370 ms, in which the game also reads the build pictures of the HUD. On `main` the models are uploaded before the first frame, so its longest frame is another one, early after the first with the scene; its parts were not measured. `set_model_meshes` was 4.6 to 6.8 s in one step before the mip chains of the base textures took their sRGB steps from a table (`texture.rs`, the same bytes) and moved to a thread. The fight's GPU p99 is 7.13 to 7.24 ms against 7.08 to 7.14 on `main` in alternating runs: the shader is the same, the cost is the 0.1 ms of dry ground drawn by the dearer pipeline while only that one exists, and none once both are there.
     **Code that is present costs, not only code that runs**: measured by leaving parts out and by a condition that is never true (which saved nothing). A screen of grass took 2.183 ms before
     the shores and bridges, 2.507 with them in the one shader and 2.212 with the second pipeline. The ruts still cost the fight about 0.2 ms this way.
  Two that cost more than they look: a uniform stretch leaves the blend of the four cells by its own branch (0.15 ms of a screen of grass), and one call for all three grounds is dearer in the fight than three with a fixed number.
* **Cost after that**, GTX 1650, 1920 x 1080, 4 samples, `main` against WP11.18c6 in alternating runs, with other builds on the processor. Fight bench, four runs a side:

  | | main (runs) | here (runs) |
  |---|---|---|
  | GPU p99, ms | 8.87 (8.85 to 9.01) | **7.45** (7.35 to 7.54) |
  | scene pass, mean / p99 | 3.71 / 7.23 | 3.21 / 5.79 |
  | frame p99 | 14.1 (12.2 to 15.6) | 12.1 (11.1 to 13.7) |

  A screen full of one ground (`gpu::ground_cost`, zoom 0.30, `day` / `clear_day`, scene pass, lowest of three alternating runs of seven rounds; mud two):

  | ground | main | here |
  |---|---|---|
  | grass of `m1` | 1.90 / 2.13 | 1.86 / 2.10 |
  | grass | 1.61 / 1.86 | 1.63 / 1.89 |
  | soil | 1.71 / 1.91 | 1.73 / 1.94 |
  | mud | 1.69 / 1.89 | 1.71 / 1.93 |
  | road | 1.82 / 2.00 | 2.00 / 2.19 |
  | rock | 1.64 / 1.85 | 1.90 / 2.11 |
  | ore | 1.47 / 1.71 | 1.62 / 1.80 |

  So the fight is 1.4 ms cheaper at its worst, and a screen of nothing but road, rock or ore 0.1 to 0.3 ms **dearer**. One call for a uniform stretch and a loop for the rest gave back about 0.1 of that and cost 0.4 in the fight.
* **Trodden soil (WP11.18c3)** took the place of the plates of cracked earth: clods, crumbs, a few stones and boot marks, no lines. Same mean, so
  no body margin moved. Its light is evened out per metre in the generator, because the layers of the family are laid without another offset and a dark
  metre would come back every 4 m (`no_tile_sized_blotch`).
* **Empty ore** has redder dust: `dust_tint` (1.24, 0.90, 0.73), `dust_amount` 0.45. In a structure's shadow 60 body cases and one close share
  on `ore0_tile` became 39 and none. The field stays within dE 4 of the bare earth. (1.28, 0.90, 0.76) at 0.60, the plan's
  end, takes the vermilion stripe on `ore2_tile` under 30 in the sun of `dusk`.

## Grass tufts (WP11.11j2, WP11.11j2b)

Presentation only. Small tufts of grass and clusters of stones on the grass family, scattered once per map on the
CPU (`sf_render::tufts`), drawn as one card an instance, turned to the camera (`tufts_gpu`, `assets/shaders/tufts.wgsl`) from
the atlas `assets/terrain/tufts/`. They need the splat's weight mask: no splat (`--splat off`, `--terrain-photo`,
a map without terrain types), no tufts. Switch: `sf_game --tufts on|off`, on by default, honouring
`tufts.enabled`. `Renderer` itself has none until `set_terrain_tufts`.

The block `tufts` of `assets/config/terrain_look.ron`:

| Key | Shipped | Range | Meaning |
|---|---|---|---|
| `enabled` | `true` | | the switch of the file |
| `manifest` | `terrain/tufts/tufts_manifest.ron` | relative path | the atlas |
| `seed` | 20261222 | any `u32` | of the scatter |
| `per_m2` | 2.5 | 0..=4 | tufts per square metre at density 1 |
| `density` | green 1.0, dry 0.8, stones_on_earth 0.10, stones_on_stone 0.25 | 0..=1 each | share of `per_m2` by leading layer |
| `mixed_from` | 48 | 1..=255 | dry weight from which green ground gets the `mixed` tuft |
| `border_clear_m` | 2.0 | 0..=8 | no root nearer than this to a cell of another type |
| `scale_min`, `scale_max` | 0.7, 1.1 | 0.25..=2, min <= max | size, times the manifest's `world_mm` |
| `cutoff` | 0.5 | 0.05..=0.95 | alpha cut |
| `ground_blend` | 0.25 | 0..=1 | pull of the colour to the `far_mean` of the ground under it |
| `lean` | 0.5 | 0..=0.8 | how far the card leans back, as a share of the camera's pitch |
| `yaw_jitter_deg` | 12 | 0..=30 | the largest yaw of a tuft from the camera's right axis, either way |
| `foot_blend`, `foot_until` | 0.7, 0.35 | 0..=1, 0.05..=1 | pull to the ground's colour at the foot, and the share of the height where only `ground_blend` is left |
| `vary_light`, `vary_hue` | 0.18, 0.08 | 0..=0.3 each | how far the tone of one tuft goes from its picture: lighter or darker, yellower or bluer |
| `height_light` | 0.30 | 0..=0.6 | the tip is this share lighter than the picture, the foot this share darker |
| `mip_bias` | -0.4 | -2..=0 | shift of the mip level: under 0 the blades stay sharp on a small card |
| `bare_from`, `bare_until` | 0.08, 0.30 | 0..=1, from < until | bare share (earth + mud + stone weight over 255) where grass tufts start to thin and where none are left |
| `fade_from_m`, `fade_until_m` | 55, 110 | 5..=400, from < until | distance from the eye |
| `wear_from`, `wear_cut` | 0.15, 0.45 | 0..=1, from < cut | wear where a tuft shrinks and is gone |
| `chunk_m` | 32 | power of two, 8..=128 | square that is culled and drawn as a whole |
| `max_drawn` | 48000 | 0..=60000 | instances in a frame; whole chunks are left out, farthest first |
| `max_total` | 600000 | 0..=1000000 | instances on a map; thinned evenly by a hash |

* **Scatter.** For every metre of a family cell the leading layer of the weight mask gives kind and density:
  green -> `green_a..c` (or `mixed`), dry -> `dry_a..b`, cracked earth and pebbles -> `stones_a..b`, mud -> none.
  Place, picture, yaw, size and fade order come from one generator a metre, seeded by an integer hash of
  `(seed, x, z)`, whose candidates are drawn one after the other; the same map always gives the same tufts. An instance is 16 bytes and the whole map is one buffer.
* **A tuft is ground.** It is lit as level ground (normal straight up) with the terrain's sun shadow; it is
  dimmed in the fog of war, darkens with the ground along the shroud's edge and is not drawn in the shroud; it leaves the haze mask alone (`docs/rules/haze_look.md`); it
  shrinks and is gone on worn ground (the wear map, read in the vertex stage).
* **Distance.** Between `fade_from_m` and `fade_until_m` a tuft drops out once the fade passes its own hash, and
  those left shrink and take the ground's mean colour. Past it nothing is drawn, not even an empty call. An
  orthographic view has no eye and does not fade.
* **Structures.** `Renderer::set_tuft_blockers` hides the tufts in the footprint of every structure the player
  **sees**, grown by `apron.margin_m` of `decal_look.ron` (`DecalFeed::tuft_blockers`). One that is not seen hides
  nothing: a bare patch would give it away. Units do not remove tufts.
* **Craters (WP11.20c).** The same list holds a disc for every living relief crater, `relief.bare` (1.5) times its rim's radius
  (`decal_look.ron`): no tuft stands in a shell hole, and the grass is back when the crater is gone. Only marks of what the
  player saw are in the list. Flat craters (relief off) remove no tufts.
* **Edges.** With 4 samples the alpha becomes coverage, with 1 it is cut at `cutoff`. Every mip down to 8 texels
  keeps the share of opaque texels of the full picture (`guarded_mips`).
* **No depth (WP11.11j2b).** Tufts are tested against the depth (`Less`) and write none, in the same place of
  the scene pass. The depth under a tuft is the ground's, so the occlusion, the haze and the soft smoke treat a
  tuft as ground: the dark blob and halo of #288 are gone (`the_occlusion_does_not_see_the_tufts`: same bytes with
  and without tufts, 1 and 4 samples). Models and structures are drawn later and tested against the ground, so a
  tuft never covers any of them (`no_tuft_covers_a_model`) and feet do not sink into grass. A contact shadow and
  ground dust now lie over the tufts in them (`a_contact_shadow_darkens_the_tufts_in_it`, 932 of 932 darker).
  Tufts are not sorted: the order is the buffer's, far to near for the fixed camera between metre rows.
* **The card.** One card, 4 vertices and 6 indices. `right` is the camera's right axis on the ground (the first row of
  `view_proj` without its y), turned by the tuft's own yaw of at most `yaw_jitter_deg` either way so that the cards do
  not read as rows; `up` is the vertical leaned back, away from the camera, by `lean` times the camera's pitch (CPU
  copy `tufts::card_axes`). Nothing depends on where the tuft is: a foot line is level on the whole screen but for the
  yaw, and a pan turns no card (`a_pan_turns_no_card`, `the_foot_line_is_level_near_the_side_of_the_screen`,
  `the_cards_stand_where_the_cpu_copy_puts_them`). The first version turned every card to the eye; its foot lines
  sloped by up to 50 degrees near the sides and turned with every pan. An orthographic view has no pitch: the card
  stands upright at its yaw. Yaw bit 0 mirrors the picture. At pitch 80 the leaned card shows at least 1.8 times the
  pixels of an upright one (`tufts_show_their_face_from_above`).
* **Tone.** The colour of the picture is taken times the tuft's own tone (`tuft_tone`, CPU copy `tufts::tone`), an
  integer hash of the yaw, size and fade bits it has already, and times `1 + height_light * (2 h - 1)` at height `h`
  of the card; then it is pulled to the ground: by `foot_blend` at the foot, so that the card has no hard dark lower
  edge, falling to `ground_blend` at `foot_until` (CPU copy `tufts::ground_pull`), and more with distance. No instance
  bytes, no change to the scatter (`every_tuft_has_its_own_tone`, `a_tuft_is_darkest_at_its_foot`,
  `the_ground_blend_pulls_the_colour`).
* **Mip bias and shimmer.** Under 0 the blades stay sharper (`the_mip_bias_keeps_the_blades`). The shimmer is pinned
  from stills: four pictures moved by a quarter of a pixel each, and the mean spread of the tuft pixels is at most 1.2
  times that at bias 0 (`the_mip_bias_does_not_shimmer`, 4 samples, eye at 10 m of a 256-pixel picture). Measured
  0.77 of 255 at 0, and 1.16 times that at -0.4, 1.21 at -0.5, 1.58 at -1 and 2.7 at -2: so -0.4 ships.
  Each of these numbers is an upper bound on the shimmer: a sharper picture also changes the normal picture (the
  blades really are sharper), and the spread counts that change too. The wind and a
  real moving camera are not in it.
* **Low walls and tufts.** A tuft rooted in front of a low wall, a sandbag or a track does not stand before it:
  where the two overlap on the screen the model covers the tuft (it is drawn later, and tested against the ground).
* **Bare ground.** For a metre whose leading layer is green or dry the density is times
  `1 - smoothstep(bare_from, bare_until, (earth + mud + stone) / 255)`. Stones keep their own density
  (`grass_tufts_thin_out_towards_bare_ground`). Where the splat shows a layer that is not the leading weight (its
  height texel is higher) a green tuft can still stand on plates; the rule thins them, it does not forbid them.
* **A structure remembered in the fog** (a ghost) does not hide tufts: the blockers follow the structures the
  player sees, as the aprons do. The ghost model is drawn after the tufts and covers those it stands on; only the
  apron margin grows back. Documented, not changed.
* **The decision** of which sets a scene hands over is `runner::terrain_sets` (a pure function of the options),
  tested without a runner by `tufts_follow_the_splat_decision`.
* **Readability** (`terrain_readability.rs`, without the ambient occlusion): the six grass tufts are within dE 4.1
  to 4.9 of their ground (`TUFT_DE`, each at least 0.3 nearer than with no pull to it), the tone farthest from
  the ground that a tuft can have is within 7.9 (the limit of 8 holds for it too; this is the mean of a whole tuft, its
  tip alone is up to 30 % lighter and is not measured), and the grass tufts move the
  mean of a ground by at most dE 1.5 (an upper bound with one card square to the camera, `1 / sin(pitch)` of its
  ground area). No body that is over the limit of 12 on the bare ground falls under it. On **bare cracked earth**
  the Meridian rifleman was under the body limit of 12 (10.4, 11.3 and 11.9) until WP11.11j1b moved the earth's
  `mean` from (108, 92, 62) to (114, 91, 62) (`far_mean` (110, 94, 63) to (116, 93, 63)): the
  rifleman of set v6 is now at 12.85 at the worst (`the_rifleman_has_room_on_cracked_earth`, held to at least 12.7), and every body on every layer that
  carries tufts (so not `mud`) is over 12 with no exception (`tufted_grass_keeps_the_body_limit_of_12`). These limits hold under the default light only; the
  ignored `splat_layer_margins_report` prints the other lights (smallest on earth: 12.66 under `neutral`, 15.2 `day`,
  13.0 `overcast`, 26.7 `dusk`). The rifleman's body is greener than the earth, so redder earth widens
  the gap. No test measures a body on `mud`: the report gives the heavy tank only dE 1.5 to 3.4 on pure mud, which
  shows in a band at the water and in patches (4.4 % of `m1`, 8.9 % of `m2` by weight; the largest patch away from the water is 265 m²).
* **Counts and memory** (as measured in WP11.11j2b; the broken ground with the turned noises of WP11.18c3 leaves `m1` 262,910, `m2` 330,542 and the generated 64-cell map
  88,391 (268,578 and 87,898 on `m1` and that map in WP11.18c1), `broken_ground_keeps_most_of_the_tufts_of_m1` holds 60 percent). `m1` 297,231 tufts, `m2` 372,360, the generated 64-cell map (seed 1)
  102,504, a generated 1024 m map 600,000 (the cap: large maps are sparser, 0.6 a square metre against 2.5 wanted;
  scattering per chunk on demand would fix that and is a package of its own). Atlas 2,796,192 B with mips plus 16 B
  a tuft: 7.6 MB on `m1`, 12.4 MB at the cap. The scatter (`what_the_scatter_costs`, release, once per map)
  takes 8 ms on `m1`, 9 ms on `m2` and 24 to 28 ms on the 1024 m map with 12 workers; the 1024 m map takes 34 to
  44 ms with 4 and 95 to 111 ms with one (an earlier session measured 76 ms: only times of one session compare).
  The result is the same for any number of workers (`the_scatter_is_the_same_for_any_number_of_workers`), and a
  thread the system refuses only makes it slower. The heights
  are read from the map (`ground::map_height`) and not from a copy: three alternating runs give 95 against 99 ms with
  one worker and 24 against 29 ms with 12. Before (#288, `per_m2` 2.0, one thread): 13.5, 17.9 and 101.8 ms.
* **The early cut.** A count pass sums the density over the family's metres; if that is more than `max_total`, a
  candidate whose rank is at or over `1.1 * max_total / expected` of the range is dropped right after its rank
  draw. The exact `thin` still runs on the rest, so the cap and the equal chance hold
  (`the_early_cut_keeps_the_tufts_of_the_full_thin`). The count does not know the clear
  border: where that takes a share `b` of the candidates away and the map would still be over the cap, it ends at
  about `1.1 * (1 - b)` of `max_total`, so under it once `b` is over 9 %. On strips of grass two cells wide (`b` 50 %)
  that is 56 % of the cap (`a_map_of_borders_ends_under_the_cap`); there is no lower bound. The generated 1024 m map
  ends at the cap exactly.
* **Cost.** scene pass at 1920 x 1080 on `m1` (`gpu::tufts_cost`, laptop GPU, release, same session, rounds 0 to 2
  alike), eye 20 / 60 / 100 m from the ground: #288 +0.13 / +0.10 / +0.03 ms at 1 sample and +0.20 / +0.21 /
  +0.03 at 4; now +0.10 / +0.08 / +0.03 and +0.16 / +0.15 / +0.04; 2 or 3 draw calls, 4,635 to 24,309 tufts. Not
  measured: a GTX 1650.
* **The numbers.** The #288 numbers were retuned for the card: `per_m2` 2.5, size 0.7 to 1.1, `ground_blend` 0.25
  (0.1 had fought the occlusion), `lean` 0.5, `bare_from` 0.08, `bare_until` 0.30, `max_total` 600,000. The
  start numbers of the plan passed every stop criterion on the first round; the fix round added the tone and the mip
  bias because close up the tufts read as flat dabs of one colour, and left those numbers.
* **Mutations verified by running:** see the table of the pull request of WP11.11j2b (depth write on, `lean` not
  read, card not turned, `ground_blend` 0 and ignored, bare factor dropped or on stones, early-cut margin 0.9, seed
  out of the hash, `terrain_sets` without the splat). Of #288: the fog tint dropped; the shroud mix dropped; the
  haze mask written "keep clear"; the wear read dropped, and read at `(z, x)`; no distance test; `max_drawn` and
  `max_total` not checked; the family check and the clear border dropped; blockers from all structures. Not caught:
  the cutouts' haze target, which writes the 0 that is there already (the islands come after).

## Bank, bed and flat squares (WP11.19c, presentation only)

Nothing here reaches `sf_sim`; the heights of the map (`Map::vertex_height`) do not change, only what is drawn and what the camera, the cursor and the
units' feet read through `Ground`.

* **The water lies `water.bed.drop_m` (0.6 m) lower than the land** it borders on. `sf_render::water_bed::WaterBed` holds, per vertex of the ground, the height of the bed and of what is seen
  (`top`: the water, or the bank on land). The bank falls from the land to the water over `bank_m` (3 m); the bed goes `deep_m` (0.6 m) further down over the first `shelf_m` (1.2 m) of the water. All four
  numbers are in `terrain_look.ron` `water.bed`, checked on loading (`water::tests`). With `drop_m` 0, on a map with no water, without the splat or with a photo, there is no bed and the ground is as before
  (`without_a_drop_there_is_no_bed`).
* **A bridge keeps the height of the land.** The bed runs on under it, the deck is a flat piece of its own and the land a bridge ends at stays level (`boats_lie_low_and_bridges_do_not`).
* **One line for the shore** (`water_map::ShoreLine`, keys `line` in `terrain_look.ron`): the steps of the cells rounded off over `round_m`, wandering by `wander_m` on waves of `wave_m`, never
  more than `most_m` (0.6 m) from the border of the cells, plus the fine tear of the edge (`tear_m` 0.2 m), so at most 1 m together (validated; `the_line_of_every_map_keeps_to_its_cells`). Waterline, bed, mud and foam
  all read this one baked line, so they agree (`the_water_ends_on_the_line_of_the_shore`). Near a bridge it blends back to the border of the cells (2 to 7 m), so that the line ends square at the deck.
* **Ground height.** `TerrainGround::height` (cursor, camera, decals, effects, units and vessels) reads `top`, so a ray at the water finds the cell it is drawn in (`a_ray_at_the_water_finds_the_cell_it_is_drawn_in`).
  The edge of a bridge belongs to it from every side (`ON_THE_EDGE_M`, `the_edge_of_a_bridge_belongs_to_it`), a low ray stops at its side (`a_low_ray_meets_the_side_of_a_bridge`), and it all holds on land that
  is not flat (`water_lies_in_sloping_land`). The grass goes down with the bank (`the_tufts_go_down_with_the_bank`).
* **All of it or nothing.** `bridge_view::lay_water` decides when the scene is made: a bed, low water and the kit on the bridges, or level water (or none), no kit and the painted deck of before. It is low when
  the water is drawn moving (`--water`, `--splat`, no photo), `drop_m` is over 0, the map has water and the models of the kit load (`the_kit_and_the_low_water_come_together`). When the tiles of the ground do not load
  after that, all of it is taken back (`without_the_tiles_the_low_water_is_taken_back`). In `sf_render` the bed, the moving water and the splat hang on one condition (`GroundSources::splat_lies`), and the ground paints for the
  kit where there is a bed (`the_deck_is_painted_for_the_kit_only_over_low_water`). The type of the deck is `deck.terrain`, and `water.joins` must be that type alone (`a_join_that_is_not_the_deck_is_refused`).
* **Worked out once.** The line and the bed are made with the scene, which at the start of the game is on the thread of the scene, and shared with the thread of the ground (`GroundSources::bed`, `a_bed_that_is_given_serves_one_ground`). A scene chosen later is made on
  the main thread, bed included, as its models and its simulation are.
* **The mesh.** Where a bridge cell has level land under it, its top is one quad, not 16 (`deck_quads`: flat only if all 25 vertices of the cell have the same height). Over a bed the finest level merges level squares into fans only where they come to lie at most `FLAT_ENOUGH_M` (0.07 m) under the ground and `OVER_GROUND_M` (0.03 m) over it on land and bank, whatever the squares beside them do to their rim (`a_merged_square_is_flat_enough`): a contact shadow lies 0.04 m over the ground and a track 0.05 m, and drawn ground above that would hide them. The box a chunk is culled by holds its water too (`the_box_of_a_chunk_holds_its_water`). Skirts close the seams between the bed and the
  chunks at other levels of detail (`skirts_close_the_seams_of_the_bed`, `flat_squares_leave_no_crack`). The skirts of the bed and of the water hang from the very edges of their own surface (`the_skirts_hang_from_the_edges_of_their_surface`). Water is its own mesh (`water_triangles`, `water_draws_of`): it reaches 1.5 m from the line onto the land (`WATER_OVER_M`; a square counts
  whole when one of its corners does) and is left out under a deck, with the depth written, so
  that what stands in the water is cut at its surface.
* **Cost** on the terrain: 8580 to 3103 triangles for the view of the bridge of `m2` at zoom 0.30 (flat squares and skirts merged). Under the closed deck of a bridge none of the ground's colour is worked out (`closed` in `terrain.wgsl`). Other costs: see `water_look.md` and `bridge_kit.md`.

### Not done

* Vessels still pass through bridge cells in the sim (`collision.md`): a boat can drive through a bridge's floats.
* The deck is cleaner than the look planned for it: no mud, no tracks, no wear on the planks.
* No reeds on the banks.
* A boat that crosses a bridge cell steps up onto the deck, because `height` there is that of the deck.
* A structure on a cell at the shore stands over the bank, which falls away under its outer edge.
* The dressing of the ground (stones, tufts by type) follows the cells, so where the line rounds a corner it does not cover the bank that comes free.
* The one-cell creek stays: the limit of 1 m from the border of the cells (`most_m` + `tear_m`) keeps it, so the line cannot widen it.

## Occupancy

Every cell has at most one **occupant**, an entity. Only structures occupy cells;
wanderers and units do not (thousands share a cell, and collision is phase 4). A
structure from the unit definitions (WP3.2, `Command::PlaceStructure`) occupies every cell
of its footprint; `docs/rules/units.md` has those rules. What follows is the one-cell
`Command::Place` of WP2.1, which the scenarios still use.

`Command::Place { kind, cell, owner }` (scenario: `Place(kind: .., owner: .., cell: (x, y))`)
creates a structure. In this order, the command is **ignored** (it counts as a
command that changed nothing, no entity is created) if

1. the cell is outside the map;
2. the terrain of the cell is not `buildable`;
3. the cell is already occupied;
4. the entity limit is reached.

Otherwise a new entity of `kind` for `owner` stands in the middle of the cell, with
the idle behaviour, and the cell is its. The entity takes the next free slot like a
spawn. Two placements on one cell in the same tick: commands run by player number, then
in scheduling order, so the lower player gets it.

A structure **does not move**: `MoveTo` and `SetWanderArea` skip it. `Despawn` removes
it and frees its cell in the same command; the slot comes back later with a higher
generation, so the old id never names the new structure.

Occupancy changes **only in the tick**, inside commands (quality rule 1). Everything
public on the world is a read-only query: `terrain_at`, `occupant_at`, `is_occupied`,
`cell_of`, `cell_at`, `occupied_cells`, `terrain`.

## Checksum

The terrain and the occupancy are part of the per-tick checksum, in two sections that
are written **only when they have content** (a terrain layer; at least one occupied
cell), after everything else. For every world without a layer and without structures
the hashed bytes are exactly what they were before WP2.1, so the existing golden
checksums and the `wander_5000` and `command_mix` values did not change. The terrain
is hashed through a digest computed once at creation (it never changes during a game),
the occupancy cell by cell in ascending order. See `sf_sim::checksum`.

## Where it is tested

* `crates/sf_data` (`map/terrain_tests.rs`, `tests/golden.rs`): loading, validation,
  file name safety, the generator's layer and its pinned hashes.
* `crates/sf_data` (`terrain_weights/tests.rs`, `tests/terrain_weights.rs`): weight-mask
  validation ranges, integer-only check, slope/band/patch/sum rules, five pinned map hashes
  and shares, ignored timing probe and false-colour picture writer.
* `crates/sf_sim/tests/terrain.rs`: queries, `Place` rules, despawn and slot reuse,
  wanderers unchanged by terrain, the checksum sections.
* `crates/sf_render` (`terrain_look/tests.rs`, `tests/terrain_types_screenshot.rs`): the
  looks, the index built from a map, and the picture (each type in its own colours, the
  material map does not matter, soft borders, level water, the shore); `tests/gpu/deck_gpu.rs`: the deck of a bridge.
* `assets/scenarios/terrain_256.ron` with `tools/sf_headless/tests/terrain.rs`: the
  256 x 256 cell playfield, terrain type and occupancy asserted per cell, and the
  pinned checksum on Linux and Windows (CI job `headless`).
