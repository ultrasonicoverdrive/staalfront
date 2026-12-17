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
| scaffolding | wear 0, bare | cut level at `scaffold_cut_permille` of the finished roof level, cut walls capped; poles, one ledger (near only), planks; toe boards as team; no lamps |
| damaged | wear 1 | soot round every scar (`scar_reach_permille` of its radius, char at the centre); team there burnt (`arch_dark`); debris round the hull; lamps kept |
| heavily damaged | wear 2 | cut along a slanted plane at `heavy_cut_permille` rising `heavy_rise_permille` (the side from the stem's hash), capped; a soot band `break_band_mm` deep under the break; rubble inside; fallen team boards on the rubble; lamps dropped |
| ruin (API only) | wear 2 | as heavily damaged, cut level at `ruin_cut_permille`; not written to the set (11.14l) |

The roof level is the height under which half of the top-down area of the upward faces above 100 mm lies.

**Caps.** A cut keeps what lies below the plane. Every cut face that looks away from the footprint centre (the
outside of a wall) gets a strip `cap_mm` wide in the plane, towards the inside, in its own material, so a broken wall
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
- Cloth, the concrete and plate layers, and `fold_height` are 11.12l-1.
