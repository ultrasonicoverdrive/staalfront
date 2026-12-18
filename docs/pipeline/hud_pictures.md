# The build pictures (WP11.17h)

The sidebar's build tiles show a small picture of each role: the role's own model, the `.glb` the game draws
for that faction, rendered by the project's own engine and code. No outside art, no photo, no concept image
(clean-room B5). The pictures are made by a tool, committed, and checked for staleness (owner decision H3 of
the HUD plan).

## Making them

```
cargo run -p sf_icon_gen -- --pictures          # software adapter (WARP on Windows, lavapipe on Linux)
cargo run -p sf_icon_gen -- --pictures --hardware   # the machine's own GPU (for measuring only)
cargo run -p sf_icon_gen -- --sheet <dir>       # contact sheets of the committed pictures, one per faction
```

It writes, under `assets/ui/pictures/`, for every priced role and each of its factions whose model for that
faction is a glTF file (`sf_data::pictures::wanted`; 47 today, 22 Meridian and 25 Veyran):

* `<role>_<faction>_<w>x<h>.png` for each size of `recipe.ron` (60 x 44 for the build tile, 120 x 88 for larger
  wells, and the 240 x 176 master, four times the tile, that WP11.17i filters down to the exact well size). Each file
  is `w x 2h`: the picture on top, its
  **team mask** under it (rgb = the light on the team area as drawn with a white team colour, alpha = team
  coverage);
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
4. **Draw** four times on a headless renderer (`Renderer::render_to_image`) at `supersample` times the
   largest size: neutral team colour on a black and on a white background, and a white and a black team
   colour on black. A pixel that is the same on black and white is the model's (the model does not depend
   on the background, the background changes every pixel it shows through), so the background comes out
   **transparent** without any alpha in the pipeline. Where the white-team and black-team drawings differ
   by more than `mask_threshold` is the team area.
5. **Post step**, integer arithmetic only: crop to the model (an infantry figure to the top
   `infantry_top_pct` of it, standing on the lower edge, because a whole figure is a sliver in a wide well;
   the roles of `whole`, the heavy gun team whose gun stands beside it, keep the whole model), filter down
   into the picture so the model fills `fill_pct` of the limiting side, keep `saturation_pct` of the
   saturation, add the soft ground shadow and the one-pixel dark rim. The filter is an **area average**
   (`resample`): each output pixel weighs every source pixel it covers by the overlap, exact fractional
   edges, colour premultiplied by alpha (round 1 took 4 x 4 point samples, about 16 of the 200 source pixels
   under a tile pixel, and aliased fine patterns; `a_fine_pattern_filters_to_its_mean`).
6. **Glyph** (infantry): the role's strategic icon (`icon` of `unit_defs.ron`, `assets/icons/<icon>.png`,
   the project's own generated icons) filtered down by the same area filter to `glyph_pct` of the
   picture's height (14 px at the tile) and laid over the bottom-left corner, the team mask cleared under
   it. Rifleman, scout and engineer models look alike at tile size; every infantry role has its own sign
   (checked: `an_infantry_picture_carries_its_role_glyph`).

The game draws the picture, then the mask times the player's colour muted as the world's light mutes it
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
* The GPU test `sf_icon_gen --test gpu_pictures` draws two models afresh (light tank, rocket trooper) and
  compares with the committed files where the model sits (within a pixel or so) and the mean colour of its
  opaque pixels (within 2 sRGB levels per channel). Measured: WARP and the laptop's GTX 1650 both 0 off;
  lavapipe (CI) prints its value in the log; an exposure 10 % lower moves the means by 4. A change of the
  renderer's shaders that keeps outline and mean colour is still not caught.
* Any edit of the `day` preset, `recipe.ron` or a model makes the pictures stale, and
  `the_committed_pictures_are_fresh` (in `sf_data` and `sf_asset_check`) turns red in whichever lane made it:
  run the generator there.

## What is measured on the committed files (`sf_icon_gen --test shipped_pictures`)

At tile size, on the sidebar's tile back (fix round, recipe version 2): the model's box fills 70 to 92 % of the
picture on its limiting side (84 to 88 %), centred left to right (an infantry picture within 3 px, its glyph's
square left out of the box), and top to bottom (a whole model) or standing on the lower edge (a cropped figure);
at least 20 % of the picture is opaque (lowest 24 %, `radar_meridian`); the brightest tenth of the model has a
contrast of at least 2.8:1 against the tile back (lowest 2.90, `harvester_meridian`; 3:1 with round 1's point
samples, which the area filter mixes with the dark seams); mean saturation at most 0.32 (highest 0.268); every
picture has a team area of at least 12 pixels (lowest 15, `radar_meridian`); no two pictures are equal at any
size; every infantry picture carries its role's glyph at every size and no two infantry roles share one.

## Size and VRAM

47 pictures x 3 sizes = 141 PNG files, 2,435,797 bytes (2.32 MiB) in the repository: 205,185 at 60 x 44,
583,234 at 120 x 88, 1,647,378 at 240 x 176 (round 1: 1,858,508 with 192 x 144). The game loads only the
tile size of the local player's faction into the UI atlas: two sprites of 60 x 44 per picture (with margins
62 x 46). The atlas is 1024 texels wide since WP11.17a; in the game's atlas (the skin and the 24 cursors fill
128 rows) one faction's pictures grow it to 512 rows: 2 MiB of VRAM instead of 512 KiB. In a fresh atlas
Meridian's set makes 256 rows and both sets 512 (all pinned exactly,
`sidebar_pictures::tests::the_atlas_room_of_the_pictures_is_pinned`). A second faction is loaded only when a
match with it starts.
