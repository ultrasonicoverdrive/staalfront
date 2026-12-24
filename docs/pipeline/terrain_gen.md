# Terrain splat tile generator (WP11.12r)

`tools/sf_terrain_gen` writes the splat tile sets: five layers and three grounds. The layers the terrain splat package (11.11j1) will sample:
`grass_green`, `grass_dry`, `earth_cracked`, `mud`, `stone_pebbles`, each as an albedo (height in alpha) and a
normal/roughness tile; and (part r2) the tuft card atlas 11.11j2 will scatter (`assets/terrain/tufts/`,
packing in its README). Same build as `sf_fx_gen` (WP11.12f), whose integer noise, image type and PNG writer
it uses: no floats, no clock in the library, fixed seeds, byte-equal reruns. Nothing downloaded,
photographed or AI-made; the CC0 photo tiles of `assets/terrain/*.png` and `tools/terrain/build_tiles.py`
are a separate mode and are not touched.

## Run

```
cargo run -p sf_terrain_gen                     # writes assets/terrain/splat/* and assets/terrain/tufts/*
cargo run -p sf_terrain_gen -- --check          # exit 1 when a file of either is missing or out of date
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
   sub-cracks, each plate with a light shade of its own. Mud: puddles in Voronoi cells of 0.7 m (a flat water
   level, dark and glossy, a crisp wobbly shore, the ground rising from it over half a radius) between
   clods of 8-20 cm that are lighter, drier and raised; no rut (ruts are the track decal's). Pebbles: three
   Voronoi layers of 110, 70 and 45 mm cells, each pebble flat-topped and tinted by its cell with one of the
   layer's three `tints`, a dark contact ring in the bed around it; a few stones of 12-20 cm in two loose
   cell sizes (jitter 90 %, so no rows). Large pebbles matter: at the start zoom one screen pixel is 3-4 cm.
2. **Grade.** The colours are graded onto the layer's `mean` and `contrast` (luma standard deviation): every
   colour's offset from the mean is scaled by one factor, so the hue variation stays.
3. **Height** goes to the albedo alpha (`height: (lo, hi)`); the **normal** is the wrapped Sobel slope of the
   same height times `relief_mm`; **roughness** maps into `roughness: (lo, hi)`.

## The ore ground (`src/ore.rs`, WP11.11j4a)

A tile of its own, not a layer of the grass family; drawn at twice the size and averaged in linear light.

1. **Strands**: two bent value noises; the `strand_pct` highest percent of the tile is strand, the rest bed. A strand
   lies up to `ridge_mm` higher.
2. **Stones** (`stones`, largest class first): placed at random, inside the strands but for `bed_pct`; each is a
   stretched, turned lump cut by a handful of planes, so it has flat faces and sharp edges. The highest one wins.
3. **Colour**: rust to amber along `ore_ramp`, moved by strand, stone, face and fine noise; some stones and rinds are
   crust. Fresh edges are lighter, deep gaps keep `gap_floor_pct` of the light. Bed: crust with ore dust.
4. **Rank** (A of `ore_nr.png`): when a stone goes as the field empties: drawn per stone, but a stone never goes before the
   one it lies on (that would leave a hole in it); the crust goes late. Then spread so that every value has the same
   share of the tile.

Tests: seam, share per rank, dark gaps, config and bytes pinned.

## Road, rock and soil (`src/ore.rs`, WP11.18c3)

The same builder with other numbers makes the tiles `road`, `rock` and, as the layer `earth_cracked` (`kind: Soil`), the trodden soil. Keys the ore does not use:
`grade` (mean and contrast, as for a layer), `sink_pct` (stones pressed into the ground), `floor_mm` (the slow swell of the ground), `damp_pct` (darker, smoother
hollows), `grey_ramp` (a share of grey stones), `prints` (boot marks), `roots`, and per class of stones `tilt_pct` and `rank_pct` (when it goes at the edge: the slabs
of the rock first, its rubble last). The soil has no rank; its normals are held to 60 degrees and its light is evened out per metre (`even_out`), because a layer of the
family is laid without another offset.

## Tufts (`src/tufts.rs`, part r2)

Eight cells of 256 texels (4 x 2) with a 4 texel clear border: three green, two dry, one mixed grass tuft,
two stone clusters. A blade is a tapered curve in Q8 texels (root, height, outward lean, a bend that puts the
lean in its upper part, root width 2-6 texels, a point at the tip), coverage from the distance to its centre
line (a one-texel soft edge), drawn in index order with straight-alpha "over"; dark at the root, light at
the tip, each blade its own shade. Then the cell's opaque texels are shifted onto the target colour: the
ground tile's measured mean, `lift_pct` lighter. Stones are half-ellipse domes on the ground line in the stone
layer's tints. Transparent texels take the cell's mean colour. Tests in `tests/tufts.rs`: config pinned and
range-checked, atlas and manifest pinned and equal to the committed files, manifest rects against the atlas
(inside, apart, coverage measured), coverage 20-45 % grass and 10-30 % stones, nothing within the border of a
cell edge, roots on the ground line and a clear top row, no black bleed, green and dry tufts within 10 RGB of
their target, GPU cost under 2.7 MiB, coverage through plain box mips printed and its floor at the 32 texel
level pinned (18 %).

## Scale at the game camera

The game camera (`camera.ron`: 45° vertical field of view) at 1080 lines shows about 1080 / (0.83 d) pixels
per metre at eye distance d: about 108 px/m fully zoomed in (12 m) and 25-30 px/m at the start zoom
(44-51 m). At 128 texels per metre that is 1.2 texels per screen pixel close in and about 4-5 at the start
zoom, where the mips do the work. The contact sheets show the tiles at 64 px/m (2 texels per pixel) and
32 px/m (4 texels per pixel), box-filtered like a mip.

## Checks (`tests/terrain.rs`)

Config pinned as literals and range-checked; every file pinned by length and FNV-1a; deterministic; the
committed files equal a fresh run; no seam (edge step against the inside steps, per channel, both images;
and exactly: every layer's whole pattern and every field size it uses gives the same value one tile on,
`every_field_repeats_exactly_once_per_tile`, which catches a soft seam the statistical test lets through);
wrapped and unwrapped Sobel agree inside; mean colour and luma contrast per layer against the 11.12r plan's
table; under 0.5 % clipped texels; the check mix (linear light, see the README) within 12 RGB of the grass
type and at least 50 from every other type and ore level (re-reads `terrain_look.ron`); the sRGB-to-linear
table and the far means pinned; the pattern survives the start zoom (luma std of the linear-light 128 and 64
texel levels: stone >= 14 and 9, mud >= 7 at 128); no tile-sized blotch (1 m block luma means std <= 1.2);
no needle normals (mean tilt <= 0.45, z >= 0.5); mud has puddles and clods (>= 15 % water in the lowest fifth
of the roughness range, flat and >= 6 luma darker; >= 40 % in the top two fifths; clods tilted >= 0.10);
normals with z >= 0.2 and no tilt; height and
normal agree on at least 95 % of the sloped texels; height mean 110-150 with a span of at least 100; raised
features lighter than the low ground; roughness inside the plan's range; the manifest names the files and
their measured means; the side is one config number (mud at 1024 has the same mean and tiles).

## Cost

Repository: 12 PNGs, 7.3 MB together (0.29 to 0.76 MB each). GPU, RGBA8 with a full mip chain: 12 x 1 MiB x
4/3 = 16 MiB (`gpu_byte_cost_is_modest`); at 1024 it would be 64 MiB.

## Known gaps

* The tiles have not been seen in the game (the engine does not read them yet); the look was judged on the
  contact sheets only.
* At the far zoom the large patches of a 4 m tile can still show their repeat faintly over a big flat area
  (grass patches, the cracked earth's plate shades); the engine's own large-scale variation and the layer mix
  are meant to break that up.
* The faction swatches on the contact sheets are approximate colours, for judging by eye only.
* The sheets' lit panel is diffuse only, so mud's glossy puddles show only as darker spots there; their
  roughness is checked by `mud_has_puddles_and_clods`, not by eye.
* The contact sheets are neither pinned nor `--check`ed: rerun `--preview` after any change of the tiles.
* Fix round 1 measured the sheets' far zoom against the plan targets of the 11.12r outcome check; the
  thresholds of the new tests are those targets (stone 128-level std lands at exactly 14.0).
