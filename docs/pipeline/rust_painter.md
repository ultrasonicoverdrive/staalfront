# The Rust texture painter (WP11.12a)

`tools/sf_model_gen/src/paint/` turns a kit `Model` (the same recipes as set v5) into **one base-colour PNG and a GLB with
`TEXCOORD_0`** whose three levels share that image. It is the Rust port of the texture step of the Blender-hosted vehicle
pipeline (`docs/pipeline/vehicles.md`, `tools/vehicles/vk_compose.py`, `vk_v5.py`, `tools/blender_kit/bk_paint.py`), with
**procedural layers only** (no photograph, so no new licence and no JPEG decoder). Proven on one model, the Meridian heavy tank
of set v5 geometry, for the owner's look check (decision gate G3 of the art-realism plan). Nothing in set v5, `unit_defs.ron` or
the game changes: the output is `assets/source/vehicles_rust/meridian_heavy_tank_painted.glb` (+ its atlas `.png`), which no role
names.

```
cargo run -p sf_model_gen -- --painted          # writes (or with --check compares) assets/source/vehicles_rust/, prints the numbers
SF_SAVE_SHOTS=docs/screenshots/wp11.12a cargo test -p sf_render --test painted_tank_pictures -- --ignored   # the pictures
```

The default run of the generator (set v5, cutscene parts) is unchanged and does not paint.

## How it works

1. **Charts** (`charts.rs`). A *piece* is a node of the kit tree (`hull`, `turret`, `barrel`). Its triangles go into up to six
   buckets by the dominant axis and sign of their normal and are projected flat on that axis, in millimetres (sides seen from
   outside with up up; the top with +X right and +Z down). Triangles of LOD0 that share a corner form a *component*; components of
   one bucket whose rectangles keep 40 mm apart and whose union stays compact share a *layer*; a layer is a chart. A LOD1 or LOD2
   triangle takes the chart of the **nearest LOD0 triangle of its bucket** (nearest in the plane, then in depth), so a piece has the
   same charts in all three levels and one image serves all of them. Faces nobody sees (undersides; on the hull the inner track
   faces further than `hide_inner_z_mm` from the axis) get no chart: all three corners go to one point of a 6 x 6 dark opaque
   patch in the corner.
   *Why not the Blender choices.* `bk_paint.py` makes charts per named piece of its own mesh groups, which the kit does not have
   (a node's mesh is one triangle soup); `vk_v5.py` gives every triangle its own isometric island at 18.7 texels/m (LOD1 and
   LOD2 beside them, at lower density), which wastes the gutter on 1,936 triangles and gives the three levels different texels.
   Charts per node and direction, shared by the levels, are the cleaner scheme the kit allows.
2. **Packing.** A shelf packer (rows by height) at the finest uniform texel size that fits, found by bisection on an integer
   (`texel16`, sixteenths of a millimetre). Gutter 2 texels, hidden patch reserved.
3. **Rasterising.** Every triangle of every level (LOD2 first, LOD0 last so LOD0 wins) is rasterised in chart space with exact
   integer edge functions (pixel centre inside, edges included). A texel keeps its triangle and its **position on the model in
   millimetres** (the blend of the corners, rounded).
4. **Occlusion** (`bvh.rs`). Own BVH of the LOD0 triangles (median split on the longest centroid axis, sorted by an integer key),
   25 rays per texel (the normal, 8 at 30 degrees, 16 at 62 degrees; azimuths in multiples of 22.5 degrees so the set is the same
   after a quarter turn, no spin per texel), `f32` slab test and Moeller-Trumbore with `+ - * /` only. One pass gives the far
   occlusion (reach 1.4 m, weighted by distance) and the **cavity** (the same rays with a 160 mm reach).
5. **Paint** (`layers.rs`), a pure function of the position, the normal and material of the triangle, the distance to its
   convex hard edges and the occlusion there; never of the image position or of a light direction (see below). Order: base colour
   of the material slot (palette; the second paint is taken down by `grade`, value 920 and saturation 780 per mille); camouflage
   on `paint` (the slot's own `camo.base`, a dull olive khaki, plus three tones up to 28 levels of lightness apart, patches of about
   1.5 m from seeded warped noise); the kit's tone (panel lines, recesses); slow tone drift and fine grain; rain streaks on steep
   faces; dirty streaks below every hatch lid (`drip`); the grime (below); a stain round every hatch lid; chipped paint on convex
   hard edges (60 mm wide; light rust brown, the sharpest chips steel grey); dust on faces that point up; dust and mud from the
   ground to 800 mm (ragged edge, more on rubber); soot round the `muzzle` and `fx_smoke` anchors; then occlusion, cavity and the
   darker underside. The noise is integer value noise (`noise.rs`).
   **Grime** (round 2, the substitute for the photographs of the Blender tank): value noise of 4 octaves, cells of 800 mm, looked
   up at a position moved by a second noise (600 mm cells, 420 mm swing; the domain warp), darkens towards a dark brown where it
   passes a threshold, 1.6 times as much on vertical faces as on roofs, plus a fine mottling at 80 mm. Fully procedural, no image.
6. **Team colour** as the alpha mask of the PNG, following `docs/art-style.md` section 3: a `team` triangle whose normal points up
   (`n.y` at least 300 per mille) is alpha 0 over a light grey (220) that keeps the shading and the colour under the alpha; a
   `team` triangle on a side is painted as `paint2` (the mask faces the game camera). **The mask grows** (round 2, `team.grow_mm`
   65): a texel on a face that points up, within 65 mm (in the horizontal plane) of a mask triangle and within 60 mm of its
   height, is mask too, so a 300 mm stripe is 430 mm wide and survives the mips better at game size; the shading of the grey is
   never below `team.light_floor` (920 per mille), so a stripe in a recess does not draw nearly black. The limit is the checker:
   the mask may be 40 % of the top-down view (`team-mask-top`), the grown mask is 37-39 %; a grow of 80 mm gave 40.4 % and fails. The material is `OPAQUE`, there is no `team`
   material in the file. **Every texel outside the charts is alpha 255** (colour dilated 4 rings from painted texels, never from
   mask texels, the rest the mean paint colour), so the mips do not average the mask in (the lesson of
   `docs/pipeline/vehicles.md`).
7. **Files** (`out.rs`). PNG by the `png` crate (pure Rust deflate, level High; already in the workspace through `sf_render`,
   `sf_data` and `sf_icon_gen`, so no new crate in the lockfile), GLB written by hand like `glb.rs`: nodes and translations as in
   the kit, one primitive per node with `POSITION`, `NORMAL` (smooth on lathed parts, `shade::corner_normals`) and `TEXCOORD_0`,
   one material with the embedded image, roots `<stem>_LOD0..2` named after the file.

**Determinism.** Geometry is integer millimetres; noise, chart maths, the rasteriser, edge distances and the colour layers are
integers (`i64`/`i128`); the only floats are in the BVH and the ray directions, which use `+ - * /` and `sqrt` on `f32` (IEEE 754
rounds them the same everywhere, no `sin`/`cos`/`pow`, no fused multiply-add is emitted by rustc), like `shade.rs`. The proof
files are pinned by length and FNV-1a 64 in `tools/sf_model_gen/tests/paint.rs` and `tools/sf_asset_check/tests/rust_painter.rs`,
run on Linux and Windows CI.

**No light direction.** The occlusion rays and the dust read only the normal and the height; no term depends on a sun. The test
`rotating_the_model_about_the_vertical_axis_gives_the_same_colours` turns the whole tank a quarter turn (noise switched off,
`Config::without_noise`, because noise is a function of absolute position) and compares the colour at every triangle centroid
(measured: worst difference 7 of 255, 9 of 1,936 points over 2, caused by rays that graze an edge); `the_four_sides_of_a_box_are_equally_bright`
checks the four sides of a box.

## Numbers (the proof tank, 512 px)

All tuning numbers are in `assets/config/model_paint.ron` (range-checked on load, pinned by `the_shipped_config_is_pinned`).

| | |
|---|---|
| triangles LOD0 / LOD1 / LOD2 | 1,936 / 476 / 132 (set v5, unchanged; the Blender tank: 3,080 / 880 / 240) |
| charts | 189 |
| texel size, density | 32.9 mm, 30.4 texels per metre (the Blender tank: 36) |
| share of the image taken by charts (gutters included) | 82 % |
| share of the image that a triangle covers | 39 % (103,251 of 262,144 texels; round 1 counted 99,801: a chart taller than wide was cut at its width; the Blender tank about 45 %) |
| team mask | 17.7 % of the visible LOD0 texels (checker rule `team-mask`, 3-25 %; 5.2 % before the mask grew); 37.2 / 38.0 / 38.6 % seen from above (`team-mask-top`, 5-40 %; 22.3 / 23.8 / 23.6 % before) |
| generation (this PC, debug profile with `sf_model_gen` at opt-level 3, one run) | about 2.1 s: 0.04 s charts and rasterising, 0.5 s occlusion and paint (8 threads), 1.5 s PNG and GLB (the `png` crate is unoptimised in the dev profile) |
| size | GLB 489,696 bytes, PNG 222,604 bytes (Blender tank 573,696 bytes) |
| GPU bytes by the engine's own counter | 1,398,100 (the 512 px image with its mip chain, counted once for three levels; the test calls `texture::texture_bytes` on the loaded model) |

## Round 2 (owner's G3 look check): numbers from the comparison pictures

`tools/measure_painted_pictures.py` (see its header) reads the pictures of `painted_tank_pictures.rs` and the empty scenes; it counts
the pixels the tank covers that are not team colour. Same renders, same lighting for all three tanks, so these are the look of the
paint as the game would draw it, shaded sides and underparts included (not the raw atlas). Mean sRGB / value of 255 / saturation per mille:

| view | set v5 | Blender | Rust before | Rust after |
|---|---|---|---|---|
| three-quarter | (96, 89, 72) / 97 / 255 | (77, 71, 55) / 79 / 312 | (75, 77, 57) / 81 / 311 | (59, 56, 46) / 64 / 344 |
| from above | (108, 99, 78) / 108 / 289 | (84, 76, 57) / 85 / 353 | (86, 87, 64) / 92 / 318 | (66, 63, 51) / 72 / 363 |
| game size (45 px) | (98, 91, 72) / 99 / 272 | (84, 80, 73) / 88 / 220 | (77, 78, 65) / 84 / 276 | (73, 71, 74) / 84 / 241 |

Before, green was above red (the sand palette plus a green camouflage tone: a pale mint); now red is above green like the Blender
tank and the Rust tank is darker than it in the two large views (the Blender tank has a pale sand rear deck that lifts its mean).
At game size the mean is the same as before: the mips average the dark paint with the pale stripes (below).

Team stripes, game size (96 x 72 pixels, the tank 45 px long); share of the tank's pixels that are clearly blue (blueness = blue minus
the mean of red and green, above 40), 95th percentile of the blueness, and the distance in sRGB between the mean team pixel and the
mean base pixel: set v5 26.6 %, p95 157, contrast 154; Blender 0.6 %, 22, 138; Rust before 3.4 %, 33, 87; **Rust after 10.6 %, 56, 85**.
So the stripes are about three times as present and the blue is nearly twice as strong as before, but still well under set v5's
vertex-coloured stripes (the mips mix a 430 mm stripe with its dark surroundings: a pale blue-grey). A wider grow is stopped by the
checker's 40 % top-down limit. Visible team mask: 5.2 % to 17.7 % of the texels (3-25 % allowed), 22-24 % to 37-39 % from above.

Pictures: `docs/screenshots/wp11.12a/rust_before_after.png` (three-quarter and game size, before left, after right) and the three
comparisons.

## What the Rust result lacks against the Blender tank

* **The photographs.** The Blender script samples three CC0 photographs (rusty metal, rust, ground) triplanar: real rust
  colour and grain where the paint has gone, chip colours from a rust photograph, real dirt texture. Here rust is absent
  and chips are a flat brown to steel, dust and mud are flat colours with noise. That is the visible gap at close zoom.
  Round 2 adds procedural grime (warped multi-octave noise) for the breakup, which looks like dirt but not like a photograph.
* **Shapes.** The Blender tank has new shapes (3,080 triangles, a cast turret, track links, a designed hull); this is the
  boxy set v5 hull with texture. The comparison is of paint, not of shape.
* **Tread lines and panel-line positions** from the design sheet (`panel_lines`, `tread` pitch): here the kit's own seam strips
  and wheels carry them as geometry, the tracks have no link lines.
* **Streaks under hatches.** Round 2 draws a dirty streak down a steep face within 900 mm sideways and 1.5 m below each hatch
  lid (`drip`); on this tank few steep faces lie that close under a lid, so most of the streaking is the general rain streaks
  and the grime. Not traced from the exact lid edge.
* **Stripes at game size.** The grown mask and the brighter grey help (see the numbers in the PR), but at about 45 px the
  mips still average a 430 mm stripe with its dark surroundings, and the stripes read as a pale blue-grey, less saturated
  than set v5's vertex-coloured stripes. The checker's 40 % top-down limit stops a wider grow.
* **Soft mask edges.** The mask is hard per triangle (alpha 0 or 255), the Blender one has a half-texel soft edge.

## Limits, and what later packages must add (buildings, the rest of the set)

* The inner-face rule (`hide_inner_z_mm`, node name `hull`) is a tank rule; a building needs its own hidden-face rule (inside
  walls, undersides, faces against another building).
* One texture per model: 512 px is enough for a tank at 30 texels per metre; a building 20 m long at the same density needs 1,024
  or 2,048 px. The shelf packer wastes the room round each chart rectangle (82 % of the image is charts, 39 % is covered); a
  better packer or tighter layers would raise the density.
* Structure states (foundation, scaffolding, damaged) share one atlas in the plan: `stages.rs` derives them from the finished
  model with generator-only `gen_` nodes (skipped here like in `glb.rs`) and would need their charts shared with the finished
  one, as LOD1/LOD2 share LOD0's.
* The painter knows the material slots of `model_palette.ron` (`paint`, `paint2`, `team`, `metal`, `rubber`, `accent`,
  `paint3`); a model with another name panics.
* A neutral model with no `team` slot gets no mask (nothing to do); a model with `team` faces that point up must stay inside the
  checker's 3-25 % (and 5-40 % from above).
* The occlusion is on LOD0 only and uses the face normal (no smoothing on lathed parts): a wheel shows faint facets in the cavity.
* No animation or damage state in the texture; damage and dirt per instance are WP11.11h.
