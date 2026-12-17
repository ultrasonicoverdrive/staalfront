# Gear data in a glb: the running gear of vehicles (WP11.11o)

What a model file must say for its wheels, sprockets, idlers, return rollers, track shoes and track band to move, and the scoop roller
of a harvester to turn. **This is the contract for the generators**: the shipped set v6 does not write it yet (a later content
package does); the engine reads it today. The engine side is `crates/sf_render/src/gear.rs` (numbers, the CPU copy of the vertex
math), `glb.rs` (`read_gear`, `GearFrame`), the `vs_gear` vertex stage of `assets/shaders/scene.wgsl`, and the rules of what drives it
are in `docs/rules/vehicle_look.md`. A test model that writes all of it is `crates/sf_render/src/gear/probe.rs`.

## The attributes

Three more texture-coordinate sets on a primitive of a gear part, **all three or none**, two floats each (glTF `FLOAT` `VEC2`):

| Attribute | `.x` | `.y` |
|---|---|---|
| `TEXCOORD_1` | `ax`: metres | `ay`: metres |
| `TEXCOORD_2` | `rate` | `wrap_m`: metres |
| `TEXCOORD_3` | `kind` | `channel` |

`TEXCOORD_0` stays the base-colour UV, as before. A vertex of a primitive without the three sets (or with `kind` 0) stands still.

**Kinds** (`kind`, an integer-valued float):

| kind | name | what the vertex does | `ax, ay` | `rate` | `wrap_m` |
|---|---|---|---|---|---|
| 0 | none | nothing (the other five numbers are ignored) | | | |
| 1 | spin | turns about the axle through `(ax, ay)`, parallel to the model's Z axis, by `phase * rate` radians **clockwise seen from +Z** (the way a wheel turns rolling towards +X) | the axle centre, metres | `1 / radius` (not 0) | 0 = none; else the phase is taken modulo `wrap_m` first: a track shoe on the arc round a sprocket sets the shoe pitch |
| 2 | slide | moves by `phase mod wrap_m` metres along `(ax, ay)` | a **unit** direction: the way the vertex moves when the vehicle drives forward (`+X` on a top run, `-X` on a bottom run) | unused | the pitch, above 0 |
| 3 | scroll | `u += phase * rate` (a texture feature therefore moves towards **smaller** `u` for a positive `rate`) | unused | `u` per metre (not 0); a top run that moves forward has a negative `rate`, a bottom run a positive one | the length of one repeat of the texture in metres; above 0 so that the offset stays small (`rate * wrap_m` should be a whole number) |

The normal of a spin vertex turns with the position. A slide and a scroll leave the normal.

**Channels** (`channel`, integer-valued float; read only when `kind` is not 0):

| channel | phase it reads |
|---|---|
| 0 | the left side: the metres driven by the left track or wheels (`-Z` of the model, left when facing `+X`) |
| 1 | the right side (`+Z`) |
| 2 | aux: the metres the scoop roller has run (a harvester while it mines) |

## The frame

* **Engine axes, always**: front `+X`, up `+Y`, the axle `+Z` (right `+Z`), metres. A file that carries gear data must be loaded with
  `axes: (front: PlusX, up: PlusY, ...)`: the loader refuses gear data under another front or up (a glTF-convention file has its
  axle on `X`, and `(ax, ay)` would mean something else). `metres_per_unit` is applied to `ax, ay, rate, wrap_m`.
* `ax, ay` are in the frame of the **node's mesh**, like `POSITION`. The loader moves them into the part's frame with the same
  node transform as the vertices, and refuses a node transform that turns the axle (a rotation about X or Y, a shear, different
  scale on X and Y). A move, a turn about Z, a uniform scale and a mirror across Z (a left track made as the mirror of the right
  one) are fine; a mirror in X or Y turns the sense of every spin and the loader flips `rate` to keep it.
* The gear belongs to the **mesh of the part that holds it** (usually `hull`). A part with gear may not be skinned or cutout, checked per part (a team primitive with gear and a cutout primitive in one part are refused in either order: `gear_and_cutout_in_one_part_are_refused_in_either_order`).
  It is drawn by its own pipeline; the vertex buffer holds 24 bytes of gear data per vertex.
* **Levels of detail**: write gear data on LOD0 and LOD1 only. The game's `gear.max_lod` (shipped 1) decides which levels move; a
  LOD2 mesh that has none is drawn by the ordinary pipeline.

## Phases and units

A **phase** is the metres of ground a side has run, **in the metres of the model** (the engine divides the world's metres by the
size the model is drawn at, so a model drawn twice as large turns its wheels half as fast and does not slip). Phase 0 draws the
model exactly as authored: author the gear in the pose of phase 0, and a vertex that does not move at phase 0 is bit for bit where
you put it.

* A road wheel of radius `r` has `rate = 1 / r`: it turns once while the vehicle drives `2 pi r`.
* **Track shoes** on a straight run are `slide` vertices, `wrap_m` = the pitch (distance between two shoes), direction forward on the
  top run and backward on the bottom one. **The shoes must be identical and evenly spaced by exactly the pitch**: a shoe moved by one
  pitch then is the picture of phase 0 and the wrap is invisible. Shoes on the arcs round the sprocket and the idler are `spin`
  vertices about that wheel's centre with `rate = 1 / (radius of the shoe's arc)` and `wrap_m` = the pitch.
* The **track band** (a texture strip) is `scroll`: it needs a texture whose `u` repeats a whole number of links and a strip of its
  own in the base-colour image (the sampler repeats; a strip packed in a chart would scroll out of it).
* Rubber and the like: any of the above.

## What the loader refuses

A gear set alone or two of three; a count that differs from `POSITION`; a value that is not finite; `kind` not 0 to 3 or `channel`
not 0 to 2 (both must be whole numbers); `rate` beyond +-1000 or `wrap_m` outside 0 to 1000; a spin or a scroll with `rate` 0; a
slide whose `(ax, ay)` is not a unit vector or whose `wrap_m` is 0; gear on a skinned or cutout mesh; gear under axes other than
front `+X`, up `+Y`; a node transform that turns the axle. The error names the part and the vertex.

## Cost

24 bytes of vertex data per vertex of a gear part (a 4000-triangle tank: about 100 KB) and a vertex stage of a few more
instructions; no extra draw call. The numbers measured are in `docs/rules/vehicle_look.md`.
