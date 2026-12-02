# Terrain tiles (WP11.10-0, WP11.10a)

`build_tiles.py` makes the photo tiles of `assets/terrain/` (grass, road, rock, bridge, four ore levels) from CC0 sources,
headless. Findings: `docs/pipeline/terrain.md`.

Blender is a tool, not shipped; it only reads the input PNGs here (its own decoder, colour
management off). Every pixel is computed with numpy in float64, and the PNG is written by the
kit's writer (`tools/blender_kit/bk_png.py` since WP11.8a: 8-bit RGB, no filter, zlib level 9; same bytes as the writer this script had), so the bytes do not depend on an image library.

## Inputs (CC0, Poly Haven)

The script reads these hashes from the texture register `tools/blender_kit/textures.json` (ids
`ph_<folder>_diff_2k` and `ph_<folder>_disp_2k`, checked by `bk_register`); the table below repeats them.

Download into a folder outside the repo, `$DL`, one sub-folder per asset (data, not code: never run
anything from it). The licence of each asset was checked on its page and on https://polyhaven.com/license
(CC0, no attribution needed) on 01-12-2026.

| Asset | Author | Files (2k PNG) | SHA-256 |
|---|---|---|---|
| Grass Ground, https://polyhaven.com/a/grass_ground | Charlotte Baglioni | `grass_ground/grass_ground_diff_2k.png` | `711341bcef8c1e7317a70e6bb39e1e63878e3946e26c93b78e3835f26bd26620` |
| | | `grass_ground/grass_ground_disp_2k.png` | `536f0c619ba74e3b29c9d38b7e9dcdcc2d8f597acb6cf297a6c752ec9e90e082` |
| Gravel Road, https://polyhaven.com/a/gravel_road | Amal Kumar | `gravel_road/gravel_road_diff_2k.png` | `a726578e0e085302b4a80c0e273f48d3b6cb0019fef95e4b7532293ee9ed7471` |
| | | `gravel_road/gravel_road_disp_2k.png` | `5dec89f740f9bb15e88f081aa33a21782bc5baf50abfe7036017574e2d49017a` |
| Rock Boulder Cracked (rock), https://polyhaven.com/a/rock_boulder_cracked | Dario Barresi, Dimitrios Savva | `rock_boulder_cracked/rock_boulder_cracked_diff_2k.png` | `4cbb4b82b00f54074762f2b2fcc85d4c6b156e065adee3c1a74164fc5a0828d5` |
| | | `rock_boulder_cracked/rock_boulder_cracked_disp_2k.png` | `57d1a87355a85a5171e5e9d2f14013c03ee89878863b70bd8b380fad1c1fca2d` |
| Wood Floor Deck (bridge), https://polyhaven.com/a/wood_floor_deck | Dimitrios Savva | `wood_floor_deck/wood_floor_deck_diff_2k.png` | `26d81fce9114b9d653770382a76c3abc9a48af0f0f3c06ae5dce53855424f278` |
| | | `wood_floor_deck/wood_floor_deck_disp_2k.png` | `bac01d56e356669057626dc7374ed512249e4334dabe644e4305a83ad00df612` |
| Red Laterite Soil Stones (the four ore levels), https://polyhaven.com/a/red_laterite_soil_stones | Amal Kumar | `red_laterite_soil_stones/red_laterite_soil_stones_diff_2k.png` | `5c307a4a880ac51cf0c637ded61cd6d40d51c1d5b6cb968d3a8a60505b4d49b5` |
| | | `red_laterite_soil_stones/red_laterite_soil_stones_disp_2k.png` | `3f0369cd6cc03ae4974e0053683818800dc775823f042767e780246998480793` |

WP11.10a licences (all CC0) were checked on the asset pages on 02-12-2026. The script makes eight tiles:
grass, road, rock, bridge (luminance only, so the hue is the type's) and `ore_0` to `ore_3`. The ore tiles
share one ground; the highest stones of its height map turn fleck-coloured, `ORE_MAX_FLECK_AREA` (15 %)
times the level's `flecks_percent` of the area (a superset from level to level), and each tile's mean is
graded onto the minimap colour of its level. No random numbers are used.

URL pattern: `https://dl.polyhaven.org/file/ph-assets/Textures/png/2k/<asset>/<asset>_<diff|disp>_2k.png`.
The script refuses to run when an input's hash differs.

## Run

Blender 4.2.23 LTS (portable zip; `blender --version`: build hash d0cbe84903e8):

```
blender -b --factory-startup -P tools/terrain/build_tiles.py -- --src $DL --out assets/terrain --size 1024
```

`--size 512` makes the half-size tiles of the comparison in the findings (write them elsewhere).
The script prints each tile's mean, the seam check and the SHA-256 of the PNG. Two runs give the
same bytes (measured on this PC, Windows, Blender's own Python and numpy). The hashes are pinned by
`crates/sf_render/tests/terrain_photo.rs`; a different Python or zlib build may write other
compressed bytes for the same pixels, which that test then reports.

## What it does

1. Checks the input hashes; reads the 2048 px diffuse (sRGB) and the height map.
2. Scales both to `--size` with a box filter (colour averaged in linear light).
3. Bakes relief shading from the height map into the colour: normals from the wrapped height
   gradient, one light from the upper left, 45 % of the difference from flat shading, so the tile
   keeps tiling. The engine reads base colour only; the shading is in the picture.
4. Cuts the contrast to 75 % about the mean and grades each channel until the tile's mean
   (sRGB bytes, the way the minimap test measures it) is the colour of its type in
   `assets/config/terrain_look.ron`.
5. Checks the edges: the seam between the last and the first column (and row) may differ by
   at most 1.5 times what two neighbouring ones do; otherwise it stops.
6. Writes the PNG.
