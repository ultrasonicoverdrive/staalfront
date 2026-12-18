# Terrain splat tile generator (WP11.12r)

`tools/sf_terrain_gen` writes the five splat tile sets the terrain splat package (11.11j1) will sample:
`grass_green`, `grass_dry`, `earth_cracked`, `mud`, `stone_pebbles`, each as an albedo (height in alpha) and a
normal/roughness tile. Same build as `sf_fx_gen` (WP11.12f), whose integer noise, image type and PNG writer
it uses: no floats, no clock in the library, fixed seeds, byte-equal reruns. Nothing downloaded,
photographed or AI-made; the CC0 photo tiles of `assets/terrain/*.png` and `tools/terrain/build_tiles.py`
are a separate mode and are not touched.

## Run

```
cargo run -p sf_terrain_gen                     # writes assets/terrain/splat/*
cargo run -p sf_terrain_gen -- --check          # exit 1 when a file is missing or out of date
cargo run -p sf_terrain_gen -- --preview docs/screenshots/wp11.12r   # also the contact sheets
cargo test -p sf_terrain_gen
```

About 2.7 s for the five sets (dev profile; the crate is built at `opt-level = 3` like `sf_fx_gen`). The
file layout and packing are in `assets/terrain/splat/README.md`; every number is in
`assets/config/terrain_gen.ron`.

## How a layer is made

1. **Pattern.** Per texel a height, a tone between the layer's `low` and `high` colour, a patch weight and a
   roughness weight (`src/layers.rs`), from fields that repeat once per tile (`src/field.rs`): value noise and
   Voronoi cells on a lattice of a whole number of cells per tile, so there is no seam by construction.
   Grass: two staggered sizes of Voronoi clumps, each a dome crossed by blades in a direction of its own.
   Cracked earth: the distance to the Voronoi cell edge (F2 - F1), wobbled by noise, for the cracks and finer
   sub-cracks. Mud: four-octave noise, wet low spots (glossier), one shallow rut. Pebbles: two staggered
   Voronoi layers of round pebbles over a gravel bed and a few large stones.
2. **Grade.** The colours are graded onto the layer's `mean` and `contrast` (luma standard deviation): every
   colour's offset from the mean is scaled by one factor, so the hue variation stays.
3. **Height** goes to the albedo alpha (`height: (lo, hi)`); the **normal** is the wrapped Sobel slope of the
   same height times `relief_mm`; **roughness** maps into `roughness: (lo, hi)`.

## Scale at the game camera

The game camera (`camera.ron`: 45° vertical field of view) at 1080 lines shows about 1080 / (0.83 d) pixels
per metre at eye distance d: about 108 px/m fully zoomed in (12 m) and 25-30 px/m at the start zoom
(44-51 m). At 128 texels per metre that is 1.2 texels per screen pixel close in and about 4-5 at the start
zoom, where the mips do the work. The contact sheets show the tiles at 64 px/m (2 texels per pixel) and
32 px/m (4 texels per pixel), box-filtered like a mip.

## Checks (`tests/terrain.rs`)

Config pinned as literals and range-checked; every file pinned by length and FNV-1a; deterministic; the
committed files equal a fresh run; no seam (edge step against the inside steps, per channel, both images);
wrapped and unwrapped Sobel agree inside; mean colour and luma contrast per layer against the 11.12r plan's
table; under 0.5 % clipped texels; the grass-family mix within 12 RGB of the grass type and at least 50 from
every other type and ore level (re-reads `terrain_look.ron`); normals with z >= 0.2 and no tilt; height and
normal agree on at least 95 % of the sloped texels; height mean 110-150 with a span of at least 100; raised
features lighter than the low ground; roughness inside the plan's range; the manifest names the files and
their measured means; the side is one config number (mud at 1024 has the same mean and tiles).

## Cost

Repository: 10 PNGs, 6.4 MB together (0.34 to 0.76 MB each). GPU, RGBA8 with a full mip chain: 10 x 1 MiB x
4/3 = 13.3 MiB (`gpu_byte_cost_is_modest`); at 1024 it would be 53.3 MiB.

## Known gaps

* The tiles have not been seen in the game (the engine does not read them yet); the look was judged on the
  contact sheets only.
* At the far zoom the large patches of a 4 m tile can still show their repeat faintly over a big flat area
  (grass patches, the cracked earth's plate shades); the engine's own large-scale variation and the layer mix
  are meant to break that up.
* The faction swatches on the contact sheets are approximate colours, for judging by eye only.
