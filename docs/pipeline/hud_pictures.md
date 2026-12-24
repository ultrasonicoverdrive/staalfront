# The build pictures (WP11.17h, staged in WP11.17m-1, scenes since WP11.17m-4, portraits since WP11.17m-6)

The sidebar's build tiles show a small picture of each role: the role's own model, the `.glb` the game draws
for that faction, rendered by the project's own engine and code. No outside art, no photo, no concept image
(clean-room B5). The pictures are made by a tool, committed, and checked for staleness (owner decision H3 of
the HUD plan).

## Making them

```
cargo run -p sf_icon_gen -- --pictures          # software adapter (WARP on Windows, lavapipe on Linux)
cargo run -p sf_icon_gen -- --pictures --hardware   # the machine's own GPU (for measuring only)
cargo run -p sf_icon_gen -- --sheet <dir>       # contact sheets of the committed pictures: cards and portraits, two per faction
```

It writes, under `assets/ui/pictures/`, for every priced role and each of its factions whose model for that
faction is a glTF file (`sf_data::pictures::wanted`; 47 today, 22 Meridian and 25 Veyran):

* `<role>_<faction>_240x176.png`: one master, which the game lays in its picture array and the graphics card scales (WP11.17m-1; the
  60 x 44 and 120 x 88 files are gone; `sizes` in `recipe.ron` may name more). The file is `w x 2h`: the picture on top, its
  **team mask** under it (rgb = the light on the team area as drawn with a white team colour, alpha = team
  coverage);
* `<role>_<faction>_225x303.png`: the upright portrait of the same model for the plate of the selection, built up in the same way (below, "The portraits");
* `pictures.ron`: one entry per picture (role, faction, model, file stem, `inputs`, the hash of what it was
  made from, and `pngs`, the hash of each file's bytes as written).

The commit is the one made with the software adapter, like the goldens.

## How a picture is made (`tools/sf_icon_gen/src/pictures.rs`)

1. **Load** the model with the engine's loader (`sf_render::glb::load_glb_file`), level 0, its parts placed
   at rest (a turret straight ahead) as the game places them; a skinned figure in its rest pose.
2. **Camera**: orthographic, from the recipe's three-quarter view (`yaw_deg`, `pitch_deg`), fitted to the
   model's vertices.
3. **Light**: the colours of the recipe's preset of `light_look.ron` (`light`: sun, sky, ground, team
   muting), times `exposure_pct` (the wells are dark), with the picture's own sun (`sun_direction_pct`, from
   the camera's side so both faces it sees are lit).
4. **Draw** six times on a headless renderer (`Renderer::render_to_image`) at `supersample` times the
   largest size: neutral team colour on a black and on a white background, and a white and a black team
   colour on black, and the neutral and the white one again in the light from behind alone. A pixel that is the same on black and white is the model's (the model does not depend
   on the background, the background changes every pixel it shows through), so the background comes out
   **transparent** without any alpha in the pipeline. Where the white-team and black-team drawings differ
   by more than `mask_threshold` is the team area.
5. **Post step**, integer arithmetic only: crop to the model (an infantry figure to the top
   `infantry_top_pct` of it, standing on the lower edge, because a whole figure is a sliver in a wide well;
   the roles of `whole` keep the whole model: the heavy gun team, whose gun stands beside it, and the demolition team, whose
   front man holds the charge before his belly), filter down
   into the picture so the model fills `fill_pct` of the limiting side, keep `saturation_pct` of the
   saturation, add the soft ground shadow and the one-pixel dark rim. The filter is an **area average**
   (`resample`): each output pixel weighs every source pixel it covers by the overlap, exact fractional
   edges, colour premultiplied by alpha (round 1 took 4 x 4 point samples, about 16 of the 200 source pixels
   under a tile pixel, and aliased fine patterns; `a_fine_pattern_filters_to_its_mean`).
6. **The scene** (`stage`, WP11.17m-4; the painted ground of WP11.17m-1 before it): the cut-out is laid in a small painted scene, integer arithmetic only, all of it from `scene` in the recipe.
   Sky from `top` to `low` with two layers of cloud and a low sun at the left, a line of far hills, a nearer line with trees, mist at their feet, then the ground in perspective with grain, two ruts of a
   track and a pool of light round the model; darker corners. Each side has its own colours (`meridian` warm dusk over dry earth, `veyran` colder over grey earth), each card its own hills and clouds and one of three horizons and three places of the sun (seed: the
   file's name; `the_cards_of_a_side_have_different_horizons_and_suns`). The model throws its outline on the ground away from the sun (`thrown`: `flat_pct`, `lean_pct`), dark where it touches it. Then the light of the picture (`grade`, `gain_pct` a side) and
   local contrast.
   **A vessel** (`afloat`: the role and how many pixels of it are under water) lies in the sea instead: one waterline stretched under the hull, straight from wheel to wheel for the two that swim, soft foam where the hull
   touches it, its dark mirror image under it, no shadow beside it (`a_hull_lies_on_one_waterline`, `a_vessel_lies_in_the_water`).
   **The light from behind** (`back_light`) is two more drawings of the model, added so that its edge stands off from the scene. **The team mask** has a soft edge of a pixel (`soft_mask`), because a stripe one pixel wide
   broke into dots when the graphics card made the picture smaller; it never leaves the model (`the_team_mask_is_soft_and_stays_on_the_model`). It gets the same light as the picture. A whole model stands `raise_pct` over the middle,
   because the foot of a tile lies over the lower part.
7. **Badge** (infantry): the role's strategic icon (`icon` of `unit_defs.ron`, `assets/icons/<icon>.png`,
   the project's own generated icons) filtered down by the same area filter to `glyph_pct` of the
   picture's height, in the two colours of `badge` (light sign on a dark disc), at the left, `glyph_up_pct` over the lower edge so that it stands over the
   tile's name; the team mask is cleared under it. Rifleman, scout and engineer models look alike at tile size; every
   infantry role has its own sign (`an_infantry_picture_carries_its_role_glyph`).

## The portraits (WP11.17m-6)

The same steps with the numbers of `portrait` in the recipe: a camera lower and more from the front (`yaw_deg` -28, `pitch_deg` 8), a size of 225 x 303, its own three horizons, its own light. What is shown is decided **by rule from what
is drawn**, not by a number for each role (`Recipe::portrait_cut`). Two models are turned under the same light (`turned`), because this camera saw the back of what they are known by:
the Meridian radar (100 degrees, the inside of its dish) and the Meridian refinery (145 degrees, its silos and the colour of its side):

* **a soldier** is cropped to the top `infantry_top_pct` (73 %) of the figure, so that his head is about a quarter of the picture high; a crew of two (`whole`) to `crew_top_pct` (84 %). If it is wider than the picture it may be at most `wider_pct` larger, and what is cut is beside the crown: the columns of the top `crown_pct` of
  the figure stay inside, so the head does (`a_portrait_has_the_whole_head_of_every_soldier_role`, measured 25 to 27 %: every head of all nine roles with a picture, both of a pair, clear of the edges and 22 to 30 % of the height, 16 to 22 % for a crew; the head is what hangs on the joint `head` of the model, its helmet with it);
* **a vehicle, a vessel or a structure** that is wider than the picture is at most `wider_pct` (30 %), a structure `structure_wider_pct` (35 %) larger than it would be whole, and what is cut is its rear: the front stands at the left edge's margin
  (`a_portrait_of_a_vehicle_or_a_structure_fills_its_frame`). The longer side of a structure is then 83 to 95 % as wide as the picture, so the whole stays recognisable. Its lowest row stands at `foot_pct` (88 %) of the height or lower, so that a low one has sky over it and no empty
  ground before it.

**The light** is not that of the cards: a warm key from the left (`sun_direction_pct`, `exposure_pct`), little from the sky (`ambient_pct`) and a cool line of light from behind (`back_light`). A model throws a shadow on itself
(`self_shadow_pct`: the engine's own shadow map; a model is drawn one metre long for it, because the map is fitted to a view of metres, `every_model_lies_in_its_shadow_map`), so there is one under every brim. A soldier is shaded
round where his faces meet at no more than `smooth_deg` (60 degrees; `smoothed`, `a_flat_ridge_is_round_and_a_corner_stays`): the pictures alone, the model in the game keeps its normals and its triangles. `grain` is two grey levels up or
down. One side of a face is at least three times as light as the other, in the committed files (`a_soldiers_face_has_a_light_side_and_a_dark_one`). The cards have none of this: their fields are 0 and their files are pinned
(`the_cards_are_the_accepted_ones`).

**Where to look** (`focus_pct` in `pictures.ron`): where across the portrait the head stands, between the heads of a crew, or the front of anything else (`front_focus_pct`). A frame narrower than the picture shows it round there.

A new role or a changed model needs no number: run the generator and look at the sheet. Only one that shows its back gets a line in `turned`.

The game draws the picture with the mask's light times the player's colour over the team area, muted as the world's light mutes it
(`sidebar_pictures::tint`, `Lighting::mute_team`, the 11.11b rule). So the tile shows what the model will
look like on the field, in the player's colour.

## Staleness: inputs, not bytes

Measured 18-12-2026 on this laptop, `heavy_tank_veyran`, the same tool run on the software adapter (Microsoft
Basic Render Driver, DX12) and on the laptop's GPU (`--hardware`):

Round 1 (recipe version 1, point-sampled filter, 192 x 144 then the largest size):

| size | pixels that differ | largest channel difference | bytes equal |
|---|---|---|---|
| 60 x 44 (+ mask) | 180 of 5280 (3.4 %) | 16 | no |
| 120 x 88 (+ mask) | 717 of 21120 (3.4 %) | 16 | no |
| 192 x 144 (+ mask) | 2145 of 55296 (3.9 %) | 109 | no |

Two runs on the same adapter gave equal bytes (both adapters). So the pictures are **not** byte-stable across
adapters, and CI's lavapipe is a third one. The check therefore compares **inputs**: `inputs` in
`pictures.ron` is the 64-bit FNV-1a hash (`sf_data::pictures::input_hash`) of the recipe text, the light
preset's numbers, the crop the role gets (`Recipe::crop_pct`, which follows the role's category and `whole`),
the model's path and bytes, every image the model names (the sibling base-colour PNGs of set v6) and, for
infantry, the glyph's icon file. A tolerance compare of the pixels was not chosen: it would need a fresh render on CI for every check
(a GPU test where today none is needed), and a picture made from an old model can be within a tolerance of
the new one while showing the old shape.

* `sf_asset_check --pictures assets` and its test `sf_asset_check --test pictures` fail when a wanted picture is
  missing, an entry is for a role that does not want one, an inputs hash no longer matches the files, a size is
  missing, a file's bytes are not those the generator wrote (`pngs`, `a_changed_png_is_found`), or a file lies
  in the folder that no entry names at a size of the recipe (`orphans`, `an_orphan_file_is_found`). The fix is
  the one command above, then commit `assets/ui/pictures`.
* `recipe.ron`'s `version` is part of the hash: bump it when the generator's code changes what it draws. The
  test `the_generator_source_matches_the_recipe_version` pins `(version, FNV-1a of src/pictures.rs)`: any
  change of the generator's code fails it until someone decides whether to bump, regenerate and re-pin.
* The GPU test `sf_icon_gen --test gpu_pictures` draws three models afresh (light tank, rocket trooper, gunboat on the sea) and
  compares with the committed files where the team area sits (within a pixel or so) and the mean colour of its
  picture (within 1 sRGB level per channel; ground included, so an exposure 10 % lower moves it by 2). WP11.17h's figures: Measured: WARP, the laptop's GTX 1650 and CI's lavapipe
  all 0 off (CI run of 7354c8d6); an exposure 10 % lower moves the means by 4. A change of the
  renderer's shaders that keeps outline and mean colour is still not caught.
* Any edit of the `day` preset, `recipe.ron` or a model makes the pictures stale, and
  `the_committed_pictures_are_fresh` (in `sf_data` and `sf_asset_check`) turns red in whichever lane made it:
  run the generator there.

* **Clear of the sign** (WP11.13b-2, recipe version 6): a soldier shown to the thigh moves to the right by as much as the sign of his role
  would cover of him (`clear_of_sign`), so the pistol of a scout and the mouth of a launcher are seen
  (`pictures::tests::a_soldier_stands_clear_of_the_sign_of_his_role`). The pictures of vehicles and structures did not change by a byte.

## What is measured on the committed files (`sf_icon_gen --test shipped_pictures`)

On the masters (recipe version 6): every pixel is opaque; the lightest tenth of the middle of a picture has a contrast of at least 2.4 : 1 against its own sky in the upper corners (lowest 2.66,
`repair_truck_meridian`); mean saturation at most 0.38 (highest 0.360, `harvester_meridian`; 0.26 before WP11.17m-4, when all stood on grey ground: the warm sky and earth are in the mean now, so this limit says little about the model); a team area of at least 250 pixels at
half cover or more (lowest 275, `power_plant_meridian`; 300 before the soft edge); no two pictures are equal; every infantry picture carries its role's badge and no two infantry roles share one. How the model fills its picture and where it
stands is measured where it is drawn, on the box before the scene is laid (`gpu_pictures`: a tank, an infantry figure and a vessel).

## Size and VRAM

**Portraits.** 47 files of 225 x 303 over their mask, 5,370,191 bytes (the grain of two levels is a fifth of that: noise does not pack); at 300 x 404 they would be about 9.6 MB (an estimate from the bytes per pixel), three times the cards, for a place of 150 x 202 on the screen at 1920 x 1080.
In the game: 47 x 225 x 303 x 4 = 12.8 MB of memory, one texture of 225 x 303 with mips = 0.35 MiB of VRAM, nothing in the UI atlas.

**Cards.** 47 PNG files, 3,358,591 bytes (3.20 MiB) in the repository (2,810,892 bytes before WP11.17m-4). The game loads all of them once, at the start of the
HUD: a texture array of 47 layers of 240 x 176 RGBA with 8 mips, 47 x 240 x 176 x 4 x 4/3 = 10.1 MiB of VRAM. The pictures take no room in the UI atlas any more
(`sidebar_pictures::tests::the_pictures_take_no_room_in_the_atlas`), and nothing is filtered or uploaded after the start.
