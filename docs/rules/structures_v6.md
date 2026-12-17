# The v6 player structures: the state harness (WP11.12l-0)

Presentation only; nothing here touches `sf_sim`. Code: `tools/sf_model_gen/src/v6/structures/`. Numbers:
`assets/design/structures_v6.ron`. Tests: `tools/sf_model_gen/tests/structures_v6.rs`.

## What a structure is

A structure is a **recipe**: a function of the level of detail, the **wear** (0 whole, 1 damaged, 2 heavily damaged)
and a **bare** flag (under construction) that returns

- its body (kit pieces in the kit's materials, no team colour),
- its team candidates, in the order they are switched on, each one panel,
- its anchors: `fx_*` (smoke, fire) and `light_*` (lamps),
- its scars: centre and radius of every hole its wear opened.

The recipe opens its own roofs (`RoofSpec.holes` of the kit) and breaks its own fittings, so a damaged roof loses
whole tile rows and shows rafters and underlay; the harness never digs holes into finished geometry.

Records (`records` in the RON): construction center 4x4 (kind 0, slab), refinery 3x4 (kind 2, earthwork), barracks
2x3 (kind 3, earthwork), vehicle factory 3x4 (kind 4, slab). A test checks the footprints against `unit_defs.ron`.
One cell is 4000 mm.

## The states

| State | Made from | Rule |
|---|---|---|
| finished | wear 0 | team candidates on until the record's aim |
| foundation | no recipe body | a concrete slab with formwork and rebar, or a graded earth pad with pegs and string lines; setting-out stripes as team; anchors on the ground |
| scaffolding | wear 0, bare | cut level at `scaffold_cut_permille` of the finished roof level, cut walls capped; poles (level 2 keeps the four corner poles, so the scaffold is as high at every level), one ledger (near only), planks; toe boards as team; no lamps |
| damaged | wear 1 | soot round every scar (`scar_reach_permille` of its radius, char at the centre); team there burnt (`arch_dark`); debris round the hull; lamps kept |
| heavily damaged | wear 2 | cut along a slanted plane at `heavy_cut_permille` rising `heavy_rise_permille` (the side from the stem's hash), capped; a soot band `break_band_mm` deep under the break; rubble inside; fallen team boards on the rubble; lamps dropped |
| ruin (API only) | wear 2 | as heavily damaged, cut level at `ruin_cut_permille`; not written to the set (11.14l) |

The roof level is the height under which half of the top-down area of the upward faces above 100 mm lies.

**Caps.** A cut keeps what lies below the plane. Every cut face that looks away from the nearest *heart* (the
middle of a volume of the building: `Built::hearts`, one per hut or wing; the middle of the body's hull when the recipe
gives none; the outside of a wall) gets a strip `max(cap_mm, wall.thick)` (400 mm, the kit's wall) wide in the plane, towards the inside, in its own material, so a broken wall
has a top. Faces within about 30 degrees of flat get none, and the inner face of a wall gets none (its outer face's
cap covers it, so no two caps fight).

**Soot** is painted per texel. `states::spots` gives a state's soot: a ball round every scar (`char_permille` at the
centre, none at the reach) and, for a break, a band (`char_permille` at the plane, none `break_band_mm` below). A
triangle a spot touches is charted for that state alone and its texels are darkened by the strongest spot; every
other triangle is shared with the other files. Debris and rubble chunks carry their soot as the triangle's tone,
written as `COLOR_0` = tone / 1000 (`soot_permille`); the engine multiplies it in.

## Team colour

- Each record has an aim (`team_aim_permille`, 150-180); every state of every structure, at every level, must land in
  `team.band_permille` (100-300) of the top-down view (highest triangle per pixel).
- No connected team panel (triangles that share a corner) is wider than `team.panel_cap_mm` (1200) in its narrower
  direction.
- The painter paints a `team` surface as the team mask: alpha 0 over the material's grey, AO included. Every other
  texel is opaque.

## The shared image

The finished model and its four states are painted into **one** image: their levels are joined (a triangle with the
same corners and material in several files is charted once), charted and painted with the props painter (AO, the
kit's layers, the team mask), and every file embeds the same PNG with its own texture coordinates. `paint.side` is
2048.

## Not done here (gaps)

- No structure of the set exists yet; `files()` is empty. 11.12l-2..4 add them. The harness is tested on `probe.rs`,
  a small plaster house on the barracks record, which has no look of its own.
- Whether the engine loader shares five identical embedded images (one texture) or uploads five is not measured
  (plan risk "VRAM"); check before l2 ships five 2048 images per structure.
- The asset checker's team-mask texel share (3-18 %) is measured per file on the shared image; a state with little
  team of its own (the scaffolding of the probe at 256 texels: 2.7 %) gets a warning.
- Ambient occlusion of a shared triangle is cast against the first file that has it (the finished model), so a
  state's own debris does not darken the shared walls of that state.

## Cloth, concrete and plate (WP11.12l-1)

Numbers: `cloth` of `structures_v6.ron` (pieces), `canvas.fold_*`, `concrete` and `plate` of `model_paint_arch.ron`
(painter). Code: `v6/structures/cloth.rs`, `v6/kit/arch_paint.rs`. Tests: `tests/structures_cloth.rs`.

- **Pieces** (kit materials only, own frame, y up, standing on y = 0, centred; every level a coarser form):
  `spans` (a canvas over 3 x 2 bays between timber poles, every bay a kit `sagging_sheet`), `draped_stack` (crates
  under a cloth: a sagging top and four skirts that flare out and hang in triangle-wave pleats to `hem_mm`; the
  skirts of two sides share their corner columns, so it is closed), `canvas_hut` (four plank walls, a ridge roof of two
  sagging canvas slopes with an eave, closed gables, the door in the +x gable, the flap, a ridge pole), `flap` (a canvas
  from a header, its inner lower corner tied up and aside by a rope). Levels: cells halve per level; level 2 of the
  hut is a closed block with a roof.
- **Canvas folds.** `fold_cell` x `fold_len` mm noise cells give a height field of long soft ridges: its slope lights
  one flank and shades the other (`fold_height`), its low parts are creases (`fold_depth`). Both 0 is the old canvas
  (pinned by measured values). This moves the painted canvas of the kit demo sheets and nothing that is pinned.
- **Concrete** (`st_concrete`, the foundation slabs and the Veyran walls): panels `panel_mm` x lift `lift_mm` with
  joints, a tie-hole grid, tone per panel and a broad cloud, rain streaks, specks, a damp foot.
- **Plate** (`st_plate`, `st_plate_dark`, the Veyran hulls and gantries): plates `plate_w` x `plate_h` with seams,
  a row of rivets `rivet_off_mm` inside every seam, tone per plate, rust, bright scuffs, rain streaks, a dirty foot.
  `st_trim` is the thin muted crimson of the Veyran base trim (plain).
- **Soot** (carried over from l0): `scar_reach_permille` 1600 -> 2200 and `char_permille` 160 -> 110, so the dark
  ring round a roof hole reaches further and is darker.

Gaps: the layers and pieces have not been seen on a real structure (l2..l4 do that); the fold relief is a shading
trick on flat triangles, not geometry; the hut's flap is not animated and not part of any state; the engine's sharing
of identical embedded images is still not measured (no structure of the set is in the game yet).
