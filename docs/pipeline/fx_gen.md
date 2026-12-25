# Effect texture generator (WP11.12f)

`tools/sf_fx_gen` writes the textures the later effect packages need, procedurally and byte for byte the
same on every platform: no `powf`, no trigonometry and no floats (but for the craters with relief and the sprites, see there); its own integer value noise
(`src/noise.rs`) and fixed point (Q12 values, Q8 lattice coordinates). Nothing in the game uses the files
yet (WP11.11e and WP11.11f will).

## Run

```
cargo run -p sf_fx_gen                      # writes assets/fx/*
cargo run -p sf_fx_gen -- --check           # exit 1 when a file is missing or out of date
cargo run -p sf_fx_gen -- --preview docs/screenshots/wp11.12f   # also the contact sheets
cargo test -p sf_fx_gen
```

About 4.5 s for all images plus the PNG encoding (dev profile; the crate is built with
`opt-level = 3` like `sf_model_gen`). Every number is in `assets/config/fx_gen.ron`; changing one changes
the pictures, so run the tool and update the pins in `tools/sf_fx_gen/tests/fx.rs` (the test prints the
new table). Output location: `assets/fx/` (no effect texture existed before; the particle config
`config/effects.ron` names no texture).

## Files

| File | Size | Content |
|---|---|---|
| `ground_decals.png` | 1024 x 1024 | atlas of 12 decals (3 aprons, 3 scorch marks, 5 craters, 1 track strip) |
| `ground_decals_nrm.png` | 1024 x 1024 | the decals' normal atlas (WP11.12r): same rectangles, relief on the craters and the track strip |
| `ground_craters.png` | 1024 x 512 | 8 shell craters of 256 px as relief (WP11.20c): 2 small, 4 medium, 2 large |
| `fx_atlas.png` | 2048 x 1024 | 12 kinds of sprites: flashes, fire, thrown earth, smoke, dust, stones, sparks (WP11.12s) |
| `smoke_puff.png` | 1024 x 1024 | 8 x 8 frames of 128 px, 64 frames, 100 ms each, billowing smoke |
| `dust_puff.png` | 768 x 768 | 8 x 8 frames of 96 px, 64 frames, 80 ms each, a flat ground dust puff (150 % wide) |
| `explosion_smoke.png` | 1024 x 1024 | 8 x 8 frames of 128 px, 64 frames, 50 ms each, a burst that starts dense and goes cold |
| `fx_manifest.ron` | text | every entry by name: pixel rectangle, world size in mm, frame grid, frame count, frame time |

GPU cost, RGBA8 with a full mip chain (a third more than the base level): 5.33 + 5.33 + 3.00 + 5.33 =
about 19.0 MiB uncompressed. A block-compressed format would cut this to a quarter; nothing here depends on it. The normal atlas of WP11.12r adds 5.33 MiB: 24.3 MiB
together. `gpu_byte_cost_is_modest` bounds each term on its own (colour atlas and normal atlas 5.5 MiB each,
the flipbooks 14 MiB; the sprite atlas, 10.7 MiB with mips, 11 MiB in `tests/sprites.rs`), so a new image adds its own term instead of loosening one total.

The manifest types (`sf_fx_gen::manifest::{Manifest, DecalEntry, FlipbookEntry}`) are what an engine
package deserialises. The sprite atlas types live in `sf_data::sprites` (WP11.11q1a), which reads and checks that part
of the manifest; the generator uses them to write and test it. The decal, crater and flipbook types are still here.
`sf_data` compiles the shipped manifest in, so the generator does not build when `assets/fx/fx_manifest.ron` is missing:
restore the file from git first.

## Decals (`ground_decals.png`)

* RGBA8, sRGB, **straight** (non-premultiplied) alpha; alpha is coverage.
* Every texel has a colour, also where alpha is 0: the colour is computed over the whole entry and the
  4 texel padding repeats the edge colour (the unused atlas is the earth colour `atlas_bleed`), so mips and
  bilinear taps never blend toward black. Tests: `transparent_texels_next_to_opaque_ones_are_not_black`.
* Entries keep off their own border (alpha at most 8 on the outermost ring, `no_decal_touches_its_border`)
  and the padded rectangles do not overlap (`manifest_rects_are_inside_and_apart`).
* No sun direction is baked in (light is per mission): craters carry only a cavity darkening and a lighter
  rim, aprons and scorch marks are flat colour. The engine multiplies with the scene light.
* Palette: muted and earthy; a test limits the brightest-minus-darkest channel of every solid texel to 48.
* `track_strip` has `tile_y: true`: it repeats seamlessly along its height. The engine wraps `v` inside the
  entry's rectangle (`rect.y + (v mod rect.h)`); the padding above and below holds the wrapped texels, so
  filtering across the seam is right. Its sides stay clear. It is a strip of two track bands with cross bars;
  one tile is 3.2 x 6.4 m.
* `world_mm` is the size on the ground. The engine may scale or rotate a decal; aprons and craters are
  round, so rotation is free.

## Decal normals (`ground_decals_nrm.png`, WP11.12r)

* RGBA8, **linear** (no sRGB tag), the same 1024 x 1024 layout and rectangles as `ground_decals.png`, so the
  engine samples it with the same UVs. The manifest names it: `decal_atlas.normal_file`
  (`Some("ground_decals_nrm.png")`; a reader without the field still parses the manifest,
  `an_older_manifest_reader_still_parses_the_manifest`).
* R = normal component along the texel columns (+x, right), G = along the texel rows (+y, down), as
  `128 + 127 * n`; B = 255 (unused); A = the colour atlas's alpha, texel for texel.
* Flat `(128, 128)` everywhere except the craters and the track strip (`the_normal_atlas_is_flat_outside_the_craters_and_the_track`).
  The relief comes from the same shape functions as the colour (`crater_shape`, `track_cover`,
  `track_ridge`), so the bumps line up with the picture: a crater is a bowl 7 % of its diameter deep with a rim
  1.8 % high (`crater_depth_permille`, `crater_rim_permille`), the bowl's normals lean toward the centre
  (`the_decal_normals_are_sane_and_bowls_lean_inward`); a track band is a rut 60 mm deep with the cross bars
  25 mm up in it (`track_depth_mm`, `track_ridge_mm`). The cross bars repeat every 0.4 m (16 per 6.4 m strip,
  the colour atlas's `bars`; the 11.12r plan said 0.2 m, the existing colour strip wins so the two line up).
* The track normal repeats along v like the colour (Sobel wrapped along the strip, padding above and below
  holds the wrapped rows): `the_track_normal_tiles_along_v_and_its_padding_wraps`; rows 0 and h-1 equal the
  wrapped Sobel and differ from a clamped one (`the_track_normal_wraps_along_v`). The config check makes
  `bars` divide the strip into periods of at least 4 texels, and the bars repeat exactly and close the loop
  (`the_track_bars_repeat_and_close_the_loop`).
* Axes for j3: R = +u (across the strip), G = +v (along, rows down); `n.xz = R' * across + G' * along`
  in `decal.wgsl` terms. G is rows-down, the opposite of the 11.11h model detail image.
* Nothing reads it yet (11.11j3 will bend the decal light with it).

## Craters as relief (`ground_craters.png`, WP11.20c)

* RGBA8, linear. RG = the normal of the height field as in the decal normals (x right, y down), B = height, A = cover. **No
  colour and no light**: those are the ground's and the sun's (`docs/rules/decal_look.md`, "Craters as relief").
* Height: `low_pct + high_pct` (24 + 14) percent of half a picture's side over the 255 steps; the level ground is the byte at
  `low / (low + high)`. A picture is `spread_pct` (215) percent of the rim's radius each way. `crater_atlas` in the manifest names
  the file, the three numbers and every picture with its class.
* Per crater in `fx_gen.ron` `craters`: how deep, how high the rim, how ragged the outline, how many streaks and clods were thrown
  out. `a_crater_has_a_bowl_a_rim_and_bare_ground_round_it` holds the shape and that no two are alike.
* The generator uses floats here, but only `+ - * /`, `floor`, comparisons and the square root, which are rounded the same way on
  every platform; the noise is the integer noise of the other pictures. The bytes are pinned as for every file.

## Sprites (`fx_atlas.png`, WP11.12s)

RGBA8, sRGB, **premultiplied in linear light**: `rgb = encode(light)`, `a` = how much of what is behind is hidden. Fire
and soot so share one draw: a flame has much light and little alpha (it adds), soot has alpha and little light (it covers).
`sprite_atlas` in the manifest holds all of the table below. The renderer draws it
([`sprite_pass.md`](../rules/sprite_pass.md)); no weapon uses it yet.

* Grid: 16 x 8 cells of 128 px. Frame `i` starts at cell `(cell.0 + i % columns * span.0, cell.1 + i / columns * span.1)`.
  The picture is that room less a **gutter of 4 px** on every side; the gutter is clear.
* `world_mm` is the size of the picture inside the gutter; `pivot_pct` is the point of it (from the left and from the top)
  that lies on the place of the effect.

| Entry | Frame, cells | Frames | ms a frame | Metres | Pivot % | Turn | Lit |
|---|---|---|---|---|---|---|---|
| `earth` | 2 x 2 | 12 | 100 | 6.5 x 6.5 | 50, 95 | Upright | yes |
| `flame` | 1 x 1 | 16, loops | 60 | 1.5 x 2.5 | 50, 95 | Upright | no |
| `fireball` | 1 x 1 | 16 | 50 | 3.5 x 3.5 | 50, 60 | Free | no |
| `wisp` | 1 x 1 | 8 | 200 | 3.0 x 3.0 | 50, 50 | Upright | yes |
| `dust` | 1 x 1 | 8 | 80 | 3.0 x 3.0 | 50, 60 | Upright | yes |
| `chunk` | 1 x 1 | 8 variants | - | 0.4 x 0.4 | 50, 50 | Free | yes |
| `spark` | 1 x 1 | 4 variants | - | 0.6 x 0.1 | 90, 50 | Along | no |
| `ember` | 1 x 1 | 4 variants | - | 0.15 x 0.15 | 50, 50 | Free | no |
| `muzzle_rifle` | 1 x 1 | 4 variants | - | 0.9 x 0.9 | 4, 50 | Along | no |
| `muzzle_machine_gun` | 1 x 1 | 4 variants | - | 1.1 x 1.1 | 4, 50 | Along | no |
| `muzzle_cannon` | 2 x 1 | 3 variants | - | 3.6 x 1.8 | 2, 50 | Along | no |
| `dot` | 1 x 1 | 1 | - | 1.0 x 1.0 | 50, 50 | Free | no |

`frame_ms` 0 means variants: pick one, do not play them. `dot` is the round particle of `effect.wgsl`, for effects without
a picture.

**Rule: RGB <= A in linear light** for all matter (`lit` entries and `dot`), within a rounding step
(`colours_are_premultiplied`). Exempt: the entries that give light themselves (`lit: false`), and the first three frames of
`earth`, which have a hot heart.

What the engine must do to draw it:

* Load it as an **sRGB** texture and blend `One, OneMinusSrcAlpha` for colour and alpha. Do not multiply by alpha again.
* Make mips by averaging in **linear light** (all four channels as stored light, no division by alpha). The gutter keeps
  **two levels** below the base clean of the neighbours; clamp the level there.
* Play a book by blending **two frames**: `mix(frame i, frame i + 1, fraction)` of the sampled texels. A looping book goes on to
  frame 0, the others end after the last.
* Turn: `Along` = +x of the picture along a direction of the world (barrel, velocity); `Upright` = stands up, only
  mirrored left and right; `Free` = any angle.
* Lit entries: multiply RGB by the light of sun and sky; no sun is baked in, only less sky where more cloud lies over it.
  Unlit entries are drawn as they are. The colour of an instance is premultiplied and is a factor on **all four channels**: a fade
  is the same factor on each, a tint has 1 in alpha, and alpha 0 makes the sprite only add light.
* A muzzle flash is **shown 40 to 80 ms**, one variant, on the muzzle.
* `wisp` is pale and nearly without colour: the engine **tints** it (black for oil smoke, grey for powder, brown for soil).

Build and check it with the commands above; `--preview <dir>` writes `sprites_contact_sheet.png` (black, grey and
ground). Tests: `tools/sf_fx_gen/tests/sprites.rs` (rules) and the pins in `tests/fx.rs`. The generator uses floats as the craters
do, and its sRGB curve is made without `powf`, so the bytes are the same on every platform. Pictures:
`docs/screenshots/wp11.12s`.

## Flipbooks

Frame `i` is at column `i % cols`, row `i / cols` (`rect = (i % cols * frame_px, i / cols * frame_px)`).

**Channel layout: RGB = a baked normal of the cloud surface, A = density.** The normal is encoded
`128 + 127 * component` with R = x to the right, G = y **up** on the screen (OpenGL style), B = z toward the
viewer; where the density is 0 it is the flat `(128, 128, 255)`. Why a normal and not a baked two-light map:
the light changes per mission, and a normal lets the engine light the sprite with whatever sun the mission
has (`diffuse = max(0, dot(n, L_billboard))`, `colour = tint * (ambient + (1 - ambient) * diffuse)`),
instead of fixing two directions in the texture. A test pins the convention (`flipbook_normals_lean_away_from_the_cloud_centre`).
The texture holds no colour: the engine tints it (grey smoke, brown dust, a hot-to-cold ramp over the frame
index for the burst). `--preview` shows one possible tint and light; those numbers are in the `preview`
section of the config and are not used by the engine.

Needed from the engine (WP11.11f): transform the sun to billboard space (x right, y up, z toward the
camera) before the dot product; sample straight alpha; blend the frame pair with the fractional time for
smooth playback if wanted (neighbouring frames differ by at most 3 / 5 / 9 mean alpha steps, pinned by
`max_frame_delta`).

Behaviour of the three books (tests `flipbook_frames_start_and_end_as_the_kind_needs`, `flipbook_frames_change_smoothly`):
smoke and dust fade in from nothing and end nearly empty (they "loop" through the empty frame); the burst
starts dense and ends nearly empty. No frame touches its own border.

## Limits

* The noise is value noise (with four octaves), so the clouds are soft blobs; there is no curl or flow
  field, and no self-shadowing is baked.
* Decals are circular blobs with irregular edges; no shape is modelled after a real crater or track.
  Aprons are subtle by design (on an olive ground they read as a worn patch, not as a picture).
* The track strip is the only tiling entry, and only along its length.
* The pictures were judged by eye only on the contact sheets (`docs/screenshots/wp11.12f`), not in the
  engine; tuning is expected once the engine packages draw them.
* PNG bytes depend on the `png` crate's encoder (pinned by `Cargo.lock`); the raw pixel pins
  (`*.rgba` rows in `tests/fx.rs`) do not.
